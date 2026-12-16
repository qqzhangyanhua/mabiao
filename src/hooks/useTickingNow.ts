import { useEffect, useState } from "react";

const DEFAULT_TICK_MS = 30_000;

/** 按间隔刷新的 `Date.now()`，给相对时间文案用。 */
export function useTickingNow(intervalMs = DEFAULT_TICK_MS): number {
  const [nowMs, setNowMs] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => {
      if (typeof document !== "undefined" && document.hidden) {
        return;
      }
      setNowMs(Date.now());
    }, intervalMs);
    const onVisibility = () => {
      if (!document.hidden) {
        setNowMs(Date.now());
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.clearInterval(id);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [intervalMs]);
  return nowMs;
}