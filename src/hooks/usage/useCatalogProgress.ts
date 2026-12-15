import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { composeStatus, isCatalogManagedStatus, isCatalogSyncing } from "../../lib/ingestStatus";
import {
  createEwmaByteRate,
  estimateRemainingSeconds,
  PROGRESS_REVEAL_DELAY_MS,
  progressPercent,
  recordByteProgress,
  type EwmaByteRateState,
} from "../../lib/progressEta";
import type { ConversationCatalogProgressDto, IngestIssue } from "../../types";

const CATALOG_PROGRESS_EVENT = "conversation-catalog-progress";

type CatalogProgressConfig = {
  bumpSessionsRevision: () => void;
  setStatus: (next: string | ((current: string) => string)) => void;
  setConversationIssues: (issues: IngestIssue[]) => void;
  loadCatalogIssues?: () => Promise<IngestIssue[]>;
};

export function useCatalogProgress({
  bumpSessionsRevision,
  setStatus,
  setConversationIssues,
  loadCatalogIssues,
}: CatalogProgressConfig) {
  const [progress, setProgress] = useState<ConversationCatalogProgressDto | null>(null);
  const [revealed, setRevealed] = useState(false);
  const [catalogProgressPercent, setCatalogProgressPercent] = useState<number | null>(null);
  // 目录事件可能早于 `ingest` 命令返回到达，所以最新的目录状态和用量文案都放在 ref 里，
  // 谁后到谁按「用量文案 + 最新目录状态」重新拼，而不是各写各的。
  const latestRef = useRef<ConversationCatalogProgressDto | null>(null);
  const revealedRef = useRef(false);
  const ewmaRef = useRef<EwmaByteRateState | null>(null);
  const etaRef = useRef<number | null>(null);
  const revealTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const usageStatusRef = useRef("");
  const configRef = useRef({
    bumpSessionsRevision,
    setStatus,
    setConversationIssues,
    loadCatalogIssues,
  });
  useEffect(() => {
    configRef.current = {
      bumpSessionsRevision,
      setStatus,
      setConversationIssues,
      loadCatalogIssues,
    };
  }, [bumpSessionsRevision, setStatus, setConversationIssues, loadCatalogIssues]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    const clearRevealTimer = () => {
      if (revealTimerRef.current !== null) {
        clearTimeout(revealTimerRef.current);
        revealTimerRef.current = null;
      }
    };

    const loadIssues = () => {
      const fetchIssues =
        configRef.current.loadCatalogIssues ??
        (() => invoke<IngestIssue[]>("get_conversation_catalog_issues"));
      fetchIssues()
        .then((issues) => {
          if (!disposed) {
            configRef.current.setConversationIssues(issues);
          }
        })
        .catch(() => {
          // 非 Tauri 环境没有命令通道，诊断保持空
        });
    };

    const publishRevealed = () => {
      const currentProgress = latestRef.current;
      if (!currentProgress || currentProgress.finished) {
        return;
      }
      const now = Date.now();
      const eta = ewmaRef.current
        ? estimateRemainingSeconds(
            ewmaRef.current,
            currentProgress.bytes_done ?? 0,
            currentProgress.bytes_total ?? 0,
            now,
          )
        : null;
      etaRef.current = eta;
      setCatalogProgressPercent(
        progressPercent(
          currentProgress.bytes_done,
          currentProgress.bytes_total,
          currentProgress.done,
          currentProgress.total,
        ),
      );
      const usage = usageStatusRef.current;
      configRef.current.setStatus((current) =>
        isCatalogManagedStatus(current, usage)
          ? composeStatus(usage, currentProgress, eta)
          : current,
      );
    };

    loadIssues();
    listen<ConversationCatalogProgressDto>(CATALOG_PROGRESS_EVENT, (event) => {
      const next = event.payload;
      const cfg = configRef.current;
      const wasActive = isCatalogSyncing(latestRef.current);
      latestRef.current = next;
      setProgress(next);

      if (next.finished) {
        clearRevealTimer();
        const wasRevealed = revealedRef.current;
        revealedRef.current = false;
        ewmaRef.current = null;
        etaRef.current = null;
        setRevealed(false);
        setCatalogProgressPercent(null);
        const usage = usageStatusRef.current;
        if (wasRevealed || next.issue_count > 0) {
          cfg.setStatus((current) =>
            isCatalogManagedStatus(current, usage) ? composeStatus(usage, next) : current,
          );
        }
        cfg.bumpSessionsRevision();
        loadIssues();
        return;
      }

      const now = Date.now();
      if (!wasActive || ewmaRef.current === null) {
        ewmaRef.current = createEwmaByteRate(now, next.bytes_done ?? 0);
        etaRef.current = null;
        revealedRef.current = false;
        setRevealed(false);
        setCatalogProgressPercent(null);
        clearRevealTimer();
        revealTimerRef.current = setTimeout(() => {
          revealTimerRef.current = null;
          if (disposed || !isCatalogSyncing(latestRef.current)) {
            return;
          }
          revealedRef.current = true;
          setRevealed(true);
          publishRevealed();
        }, PROGRESS_REVEAL_DELAY_MS);
        return;
      }

      ewmaRef.current = recordByteProgress(ewmaRef.current, next.bytes_done ?? 0, now);
      if (revealedRef.current) {
        publishRevealed();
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
        // 非 Tauri 环境没有事件通道，目录同步状态保持空闲
      });
    return () => {
      disposed = true;
      clearRevealTimer();
      unlisten?.();
    };
  }, []);

  /** 新一轮用量阶段开始：上一轮已结束的目录结果（含问题数）不再属于这次的状态文案。 */
  const beginUsageStage = useCallback(() => {
    if (latestRef.current?.finished) {
      latestRef.current = null;
    }
  }, []);

  /** 用量阶段完成：记下用量文案，并叠上此刻已知的目录状态后显示（未超过 700ms 阈值时不闪烁同步中）。 */
  const publishUsageStatus = useCallback(
    (text: string) => {
      usageStatusRef.current = text;
      const latest = latestRef.current;
      const effectiveProgress =
        latest && (latest.finished || revealedRef.current) ? latest : null;
      setStatus(composeStatus(text, effectiveProgress, revealedRef.current ? etaRef.current : null));
    },
    [setStatus],
  );

  const relocalizeUsage = useCallback(
    (previous: string, next: string) => {
      usageStatusRef.current = next;
      const latest = latestRef.current;
      const effectiveProgress =
        latest && (latest.finished || revealedRef.current) ? latest : null;
      setStatus((current) =>
        isCatalogManagedStatus(current, previous)
          ? composeStatus(next, effectiveProgress, revealedRef.current ? etaRef.current : null)
          : current,
      );
    },
    [setStatus],
  );

  return {
    catalogSyncing: revealed && isCatalogSyncing(progress),
    catalogProgressPercent: revealed && isCatalogSyncing(progress) ? catalogProgressPercent : null,
    beginUsageStage,
    publishUsageStatus,
    relocalizeUsage,
  };
}
