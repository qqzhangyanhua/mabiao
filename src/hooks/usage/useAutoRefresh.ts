import { useEffect, useRef, useState } from "react";
import { AUTO_REFRESH_STORAGE_KEY, loadAutoRefresh } from "./constants";
import type { IngestRunOptions } from "./usageBackend";
import { t } from "../../i18n/index";

export function useAutoRefresh(
  runIngest: (label: string, options?: IngestRunOptions) => Promise<void>,
  reportError: (error: unknown) => void,
) {
  const [autoRefresh, setAutoRefresh] = useState<string>(loadAutoRefresh);
  const runIngestRef = useRef(runIngest);

  useEffect(() => {
    runIngestRef.current = runIngest;
  }, [runIngest]);

  useEffect(() => {
    try {
      window.localStorage.setItem(AUTO_REFRESH_STORAGE_KEY, autoRefresh);
    } catch {
      // localStorage 不可用时忽略，仅影响下次启动是否记住选择
    }
    const minutes = Number(autoRefresh);
    if (autoRefresh === "off" || !Number.isFinite(minutes) || minutes <= 0) {
      return;
    }
    const id = window.setInterval(() => {
      runIngestRef.current(t("定时刷新"), { background: true }).catch(reportError);
    }, minutes * 60_000);
    return () => window.clearInterval(id);
  }, [autoRefresh, reportError]);

  return { autoRefresh, setAutoRefresh };
}
