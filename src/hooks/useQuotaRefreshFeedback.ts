import { useCallback, useEffect, useRef, useState } from "react";
import type { QuotaRefreshFeedback } from "../components/type";

const FEEDBACK_DURATION_MS = 2000;

/**
 * 单行/单卡额度刷新完成后的短暂状态反馈（约 2 秒显示 ✓ 或 ✗ 后恢复刷新图标）。
 * 按目标 ID 独立计时，组件卸载或同目标重复刷新时自动清理旧定时器。
 */
export function useQuotaRefreshFeedback() {
  const [feedback, setFeedback] = useState<Readonly<Record<string, QuotaRefreshFeedback>>>({});
  const timersRef = useRef<Map<string, number>>(new Map());

  useEffect(() => {
    const timers = timersRef.current;
    return () => {
      for (const handle of timers.values()) {
        window.clearTimeout(handle);
      }
      timers.clear();
    };
  }, []);

  const flash = useCallback((target: string, status: QuotaRefreshFeedback) => {
    const timers = timersRef.current;
    const prev = timers.get(target);
    if (prev !== undefined) {
      window.clearTimeout(prev);
    }
    setFeedback((current) => ({ ...current, [target]: status }));
    const handle = window.setTimeout(() => {
      timers.delete(target);
      setFeedback((current) => {
        if (!(target in current)) return current;
        const next = { ...current };
        delete next[target];
        return next;
      });
    }, FEEDBACK_DURATION_MS);
    timers.set(target, handle);
  }, []);

  return { feedback, flash };
}
