import { MoreHorizontal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { ExportAction } from "../export-action";
import { useI18n } from "../i18n/provider";
import { Button } from "./ui/button";

export function OverflowMenu({ actions }: { actions: ExportAction[] }) {
  const { m } = useI18n();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    function onPointer(event: MouseEvent) {
      if (!ref.current?.contains(event.target as Node)) setOpen(false);
    }
    function onKey(event: KeyboardEvent) {
      if (event.key === "Escape") setOpen(false);
    }
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  if (actions.length === 0) return null;

  return (
    <div ref={ref} className="relative">
      <Button
        type="button"
        variant="outline"
        size="icon"
        aria-label={m.common.more}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
      >
        <MoreHorizontal size={16} />
      </Button>
      {open && (
        <div
          role="menu"
          className="glass absolute right-0 z-20 mt-1.5 min-w-40 rounded-xl bg-popover p-1 shadow-[0_14px_32px_-10px_var(--shadow-soft)]"
        >
          {actions.map((action) => (
            <button
              key={action.label}
              type="button"
              role="menuitem"
              disabled={action.disabled}
              onClick={() => {
                action.onClick();
                setOpen(false);
              }}
              className="block w-full rounded-lg px-2.5 py-1.5 text-left text-[13px] text-foreground hover:bg-secondary disabled:opacity-50"
            >
              {action.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
