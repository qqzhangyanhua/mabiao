import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Icon, type IconName } from "../../icons";
import { t } from "../../i18n/index";

export type ToastTone = "info" | "success" | "warn" | "error";

export type ToastInput = {
  message: string;
  tone?: ToastTone;
  durationMs?: number;
  action?: {
    label: string;
    onClick: () => void;
  };
};

type ToastItem = ToastInput & {
  id: number;
  tone: ToastTone;
};

type ToastContextValue = {
  push: (input: ToastInput) => number;
  dismiss: (id: number) => void;
};

const ToastContext = createContext<ToastContextValue>({
  push: () => 0,
  dismiss: () => undefined,
});

const TONE_ICON: Record<ToastTone, IconName> = {
  info: "info",
  success: "checkCircle",
  warn: "alertTriangle",
  error: "xCircle",
};

const MAX_TOASTS = 4;
const DEFAULT_DURATION_MS = 3200;

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([]);
  const nextId = useRef(1);
  const timers = useRef(new Map<number, number>());

  const dismiss = useCallback((id: number) => {
    const timer = timers.current.get(id);
    if (timer != null) {
      window.clearTimeout(timer);
      timers.current.delete(id);
    }
    setItems((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const push = useCallback(
    (input: ToastInput): number => {
      const id = nextId.current++;
      const tone = input.tone ?? "info";
      const duration = input.durationMs ?? DEFAULT_DURATION_MS;
      setItems((prev) => [...prev.slice(-(MAX_TOASTS - 1)), { ...input, id, tone }]);
      if (duration > 0) {
        const timer = window.setTimeout(() => dismiss(id), duration);
        timers.current.set(id, timer);
      }
      return id;
    },
    [dismiss],
  );

  useEffect(() => {
    const map = timers.current;
    return () => {
      for (const timer of map.values()) {
        window.clearTimeout(timer);
      }
      map.clear();
    };
  }, []);

  const value = useMemo(() => ({ push, dismiss }), [push, dismiss]);

  return (
    <ToastContext.Provider value={value}>
      {children}
      {items.length > 0 ? (
        <div className="toast-viewport" aria-live="polite" aria-atomic="false">
          {items.map((item) => (
            <div
              key={item.id}
              className={`toast-card is-${item.tone}`}
              role={item.tone === "error" ? "alert" : "status"}
            >
              <span className="toast-icon" aria-hidden="true">
                <Icon name={TONE_ICON[item.tone]} size={15} />
              </span>
              <span className="toast-message">{item.message}</span>
              {item.action ? (
                <button
                  type="button"
                  className="toast-action"
                  onClick={() => {
                    item.action?.onClick();
                    dismiss(item.id);
                  }}
                >
                  {item.action.label}
                </button>
              ) : null}
              <button
                type="button"
                className="toast-close"
                aria-label={t("关闭提示")}
                onClick={() => dismiss(item.id)}
              >
                <Icon name="close" size={13} />
              </button>
            </div>
          ))}
        </div>
      ) : null}
    </ToastContext.Provider>
  );
}

export function useToast(): ToastContextValue {
  return useContext(ToastContext);
}
