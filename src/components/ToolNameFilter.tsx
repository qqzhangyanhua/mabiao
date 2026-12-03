import { useState } from "react";
import { useAnchoredPanel } from "../hooks/useAnchoredPanel";
import { useDismissible } from "../hooks/useDismissible";
import { Icon } from "../icons";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function ToolNameFilter({
  options,
  selected,
  onChange,
}: {
  options: string[];
  selected: string[];
  onChange: (names: string[]) => void;
}) {
  const { open, setOpen, rootRef } = useDismissible();
  const panelStyle = useAnchoredPanel(open, rootRef);
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const visible = options.filter(
    (name) => needle === "" || name.toLowerCase().includes(needle),
  );
  const summary =
    selected.length === 0 ? t("全部工具") : selected.length === 1 ? selected[0] : t("已选 {v0} 个工具", { v0: selected.length });

  function toggle(name: string) {
    if (selected.includes(name)) {
      onChange(selected.filter((item) => item !== name));
      return;
    }
    onChange([...selected, name]);
  }

  return (
    <div className="multi-select" ref={rootRef}>
      <button
        type="button"
        className="chip-field multi-select-trigger"
        onClick={() => setOpen((value) => !value)}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={t("工具名：{v0}", { v0: summary })}
      >
        <span className="chip-range">{summary}</span>
        <Icon name="chevron" size={12} className={open ? "select-caret open" : "select-caret"} />
      </button>
      {open ? (
        <div className="multi-select-panel" role="listbox" aria-label={t("工具名")} aria-multiselectable="true" style={panelStyle}>
          <input
            className="multi-select-search"
            type="search"
            placeholder={t("搜索工具…")}
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            aria-label={t("搜索工具名")}
          />
          <div className="multi-select-actions">
            <Button variant="text" onClick={() => onChange([])}>
              {t("清空")}</Button>
          </div>
          <div className="multi-select-list">
            {visible.map((name) => (
              <label className="multi-select-item" key={name}>
                <input
                  type="checkbox"
                  checked={selected.includes(name)}
                  onChange={() => toggle(name)}
                />
                <span>{name}</span>
              </label>
            ))}
            {visible.length === 0 ? <div className="multi-select-empty">{t("无匹配工具")}</div> : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}
