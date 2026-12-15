import { useEffect, useRef } from "react";

/** 窗口隐藏后触发瞬态派生缓存全量回收的延迟阈值（30 秒）。 */
export const HIDDEN_RECLAIM_DELAY_MS = 30_000;

/** 窗口可见但无交互达到该阈值后回收离屏派生缓存与后端空闲页（5 分钟）。 */
export const IDLE_RECLAIM_DELAY_MS = 5 * 60_000;

const ACTIVITY_THROTTLE_MS = 5_000;
const ACTIVITY_EVENTS = ["pointerdown", "keydown", "wheel", "focus"] as const;

type IdleCacheReclaimOptions = {
  onReclaim: (options: { includeActiveView: boolean }) => boolean;
  onResume: () => void;
  hiddenDelayMs?: number;
  idleDelayMs?: number;
};

export function useIdleCacheReclaim({
  onReclaim,
  onResume,
  hiddenDelayMs = HIDDEN_RECLAIM_DELAY_MS,
  idleDelayMs = IDLE_RECLAIM_DELAY_MS,
}: IdleCacheReclaimOptions): void {
  const callbacksRef = useRef({ onReclaim, onResume });
  useEffect(() => {
    callbacksRef.current = { onReclaim, onResume };
  }, [onReclaim, onResume]);

  useEffect(() => {
    if (typeof document === "undefined" || typeof window === "undefined") {
      return;
    }
    let hiddenTimer: ReturnType<typeof setTimeout> | null = null;
    let idleTimer: ReturnType<typeof setTimeout> | null = null;
    let lastActivityAt = 0;

    const clearHiddenTimer = () => {
      if (hiddenTimer !== null) {
        clearTimeout(hiddenTimer);
        hiddenTimer = null;
      }
    };

    const clearIdleTimer = () => {
      if (idleTimer !== null) {
        clearTimeout(idleTimer);
        idleTimer = null;
      }
    };

    const armIdleTimer = () => {
      clearIdleTimer();
      if (document.hidden) {
        return;
      }
      idleTimer = setTimeout(() => {
        idleTimer = null;
        if (!document.hidden) {
          callbacksRef.current.onReclaim({ includeActiveView: false });
        }
      }, idleDelayMs);
    };

    const armHiddenTimer = () => {
      clearIdleTimer();
      clearHiddenTimer();
      hiddenTimer = setTimeout(() => {
        hiddenTimer = null;
        if (document.hidden) {
          callbacksRef.current.onReclaim({ includeActiveView: true });
        }
      }, hiddenDelayMs);
    };

    const handleVisibilityChange = () => {
      if (document.hidden) {
        armHiddenTimer();
      } else {
        clearHiddenTimer();
        callbacksRef.current.onResume();
        armIdleTimer();
      }
    };

    const handleActivity = () => {
      if (document.hidden) {
        return;
      }
      const now = Date.now();
      if (idleTimer !== null && now - lastActivityAt < ACTIVITY_THROTTLE_MS) {
        return;
      }
      lastActivityAt = now;
      armIdleTimer();
    };

    if (document.hidden) {
      armHiddenTimer();
    } else {
      armIdleTimer();
    }

    document.addEventListener("visibilitychange", handleVisibilityChange);
    for (const eventName of ACTIVITY_EVENTS) {
      window.addEventListener(eventName, handleActivity, { passive: true });
    }

    return () => {
      clearHiddenTimer();
      clearIdleTimer();
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      for (const eventName of ACTIVITY_EVENTS) {
        window.removeEventListener(eventName, handleActivity);
      }
    };
  }, [hiddenDelayMs, idleDelayMs]);
}
