import { useEffect, useRef, type ReactNode } from "react";
import { Icon } from "../../icons";
import { consumeEscape } from "../../lib/escapeShortcut";
import { Button } from "./Button";
import { t } from "../../i18n/index";

export type SideDrawerNavProps = {
  groupLabel: string;
  prevLabel: string;
  nextLabel: string;
  canPrev: boolean;
  canNext: boolean;
  onPrev: () => void;
  onNext: () => void;
};

export function SideDrawerToolbar({
  extra,
  nav,
  closeLabel,
  onClose,
}: {
  extra?: ReactNode;
  nav?: SideDrawerNavProps;
  closeLabel: string;
  onClose: () => void;
}) {
  return (
    <div className="side-drawer-toolbar trend-session-toolbar">
      {extra}
      {nav ? (
        <div className="side-drawer-nav" role="group" aria-label={t(nav.groupLabel)}>
          <Button
            variant="icon"
            aria-label={t(nav.prevLabel)}
            title={t(nav.prevLabel)}
            disabled={!nav.canPrev}
            onClick={nav.onPrev}
          >
            <Icon name="chevron" size={13} />
          </Button>
          <Button
            variant="icon"
            aria-label={t(nav.nextLabel)}
            title={t(nav.nextLabel)}
            disabled={!nav.canNext}
            onClick={nav.onNext}
          >
            <Icon name="chevron" size={13} className="flip" />
          </Button>
        </div>
      ) : null}
      <Button variant="icon" aria-label={closeLabel} title={t("关闭 (Esc)")} onClick={onClose}>
        <Icon name="close" size={14} />
      </Button>
    </div>
  );
}

export function SideDrawer({
  titleId,
  backdropClassName,
  backdropTestId,
  drawerClassName,
  onClose,
  children,
}: {
  titleId: string;
  backdropClassName?: string;
  backdropTestId?: string;
  drawerClassName?: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const drawerRef = useRef<HTMLElement>(null);
  const startedInsideRef = useRef(false);
  const onCloseRef = useRef(onClose);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useEffect(() => {
    const drawer = drawerRef.current;
    drawer?.focus({ preventScroll: true });

    const focusable = () =>
      Array.from(
        drawer?.querySelectorAll<HTMLElement>(
          'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])',
        ) ?? [],
      );

    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented) {
        return;
      }
      if (document.querySelector(".command-palette-backdrop")) {
        return;
      }
      if (consumeEscape(event)) {
        onCloseRef.current();
        return;
      }
      if (event.key !== "Tab") {
        return;
      }
      const controls = focusable();
      if (controls.length === 0) {
        event.preventDefault();
        drawer?.focus({ preventScroll: true });
        return;
      }
      const first = controls[0];
      const last = controls[controls.length - 1];
      const active = document.activeElement;
      if (!drawer?.contains(active)) {
        event.preventDefault();
        (event.shiftKey ? last : first).focus();
        return;
      }
      if (event.shiftKey && (active === first || active === drawer)) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && active === last) {
        event.preventDefault();
        first.focus();
      }
    }

    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, []);

  return (
    <div
      className={
        backdropClassName ? `side-drawer-backdrop ${backdropClassName}` : "side-drawer-backdrop"
      }
      data-testid={backdropTestId}
      onMouseDown={(event) => {
        startedInsideRef.current = event.target !== event.currentTarget;
      }}
      onClick={(event) => {
        if (event.target === event.currentTarget && !startedInsideRef.current) {
          onClose();
        }
        startedInsideRef.current = false;
      }}
    >
      <aside
        ref={drawerRef}
        className={drawerClassName ? `side-drawer ${drawerClassName}` : "side-drawer"}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
      >
        {children}
      </aside>
    </div>
  );
}
