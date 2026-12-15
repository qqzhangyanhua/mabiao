import { useEffect, useRef, useState } from "react";
import { t } from "../i18n/index";
import { consumeEscape } from "../lib/escapeShortcut";
import { Icon } from "../icons";

export function ConversationProjectGroupMenu({
  onRelocate,
}: {
  onRelocate: () => void;
}) {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) {
      return;
    }
    function onPointerDown(event: MouseEvent) {
      if (wrapRef.current && !wrapRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    }
    function onKeyDown(event: KeyboardEvent) {
      if (consumeEscape(event)) {
        setOpen(false);
      }
    }
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open]);

  return (
    <div
      ref={wrapRef}
      className="conversation-project-group-menu-wrap"
      onClick={(event) => event.stopPropagation()}
    >
      <button
        type="button"
        className="conversation-project-group-menu-trigger"
        aria-label={t("项目操作菜单")}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((current) => !current)}
      >
        <span aria-hidden="true">···</span>
      </button>
      {open ? (
        <div className="conversation-project-group-menu" role="menu">
          <button
            type="button"
            role="menuitem"
            className="conversation-project-group-menu-item"
            onClick={() => {
              setOpen(false);
              onRelocate();
            }}
          >
            <Icon name="project" size={13} />
            <span>{t("迁移项目会话")}</span>
          </button>
        </div>
      ) : null}
    </div>
  );
}
