import { useState, type ReactNode } from "react";
import { Icon, type IconName } from "../../icons";
import { useAnchoredPanel } from "../../hooks/useAnchoredPanel";
import { useDismissible } from "../../hooks/useDismissible";
import { t } from "../../i18n/index";
import { Button } from "./Button";

export function MultiSelect({
  label,
  icon,
  options,
  selected,
  renderLabel,
  renderIcon,
  disabled,
  onChange,
}: {
  label: string;
  icon?: IconName;
  options: string[];
  selected: string[];
  renderLabel?: (value: string) => string;
  renderIcon?: (value: string) => ReactNode;
  disabled?: boolean;
  onChange: (values: string[]) => void;
}) {
  const { open, setOpen, rootRef } = useDismissible();
  const panelStyle = useAnchoredPanel(open, rootRef);
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const visible = options.filter((option) => {
    const text = (renderLabel ? renderLabel(option) : option).toLowerCase();
    return q === "" || text.includes(q) || option.toLowerCase().includes(q);
  });

  function toggleValue(value: string) {
    if (selected.includes(value)) {
      onChange(selected.filter((item) => item !== value));
    } else {
      onChange([...selected, value]);
    }
  }

  const summary =
    selected.length === 0
      ? label
      : selected.length === 1
        ? renderLabel
          ? renderLabel(selected[0] ?? "")
          : (selected[0] ?? label)
        : t("已选 {v0} 项", { v0: selected.length });

  return (
    <div className="multi-select" ref={rootRef}>
      <button
        type="button"
        className="chip-field multi-select-trigger"
        disabled={disabled}
        onClick={() => setOpen((value) => !value)}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={`${label}：${summary}`}
      >
        {selected.length === 1 && selected[0] && renderIcon ? renderIcon(selected[0]) : null}
        {icon ? <Icon name={icon} size={14} /> : null}
        <span className="chip-range">{summary}</span>
        <Icon name="chevron" size={12} className={open ? "select-caret open" : "select-caret"} />
      </button>
      {open ? (
        <div className="multi-select-panel" role="listbox" aria-label={label} style={panelStyle}>
          <input
            className="multi-select-search"
            type="search"
            placeholder={t("搜索…")}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            aria-label={t("{v0}搜索", { v0: label })}
          />
          <div className="multi-select-actions">
            <Button variant="text" onClick={() => onChange([])}>
              {t("清空")}
            </Button>
            <Button variant="text" onClick={() => onChange(options)}>
              {t("全选")}
            </Button>
          </div>
          <div className="multi-select-list">
            {visible.map((option) => (
              <label className="multi-select-item" key={option}>
                <input
                  type="checkbox"
                  checked={selected.includes(option)}
                  onChange={() => toggleValue(option)}
                />
                {renderIcon ? renderIcon(option) : null}
                <span>{renderLabel ? renderLabel(option) : option}</span>
              </label>
            ))}
            {visible.length === 0 ? <div className="multi-select-empty">{t("无匹配项")}</div> : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}
