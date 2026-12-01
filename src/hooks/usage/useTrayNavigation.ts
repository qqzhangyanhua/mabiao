import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

export const TRAY_NAVIGATE_EVENT = "tray-navigate";

export function useTrayNavigation(onNavigate: () => void): void {
  const onNavigateRef = useRef(onNavigate);
  useEffect(() => {
    onNavigateRef.current = onNavigate;
  }, [onNavigate]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    listen(TRAY_NAVIGATE_EVENT, () => {
      if (!disposed) {
        onNavigateRef.current();
      }
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // 非 Tauri 环境没有事件通道
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
}
