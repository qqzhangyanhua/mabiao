import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { useI18n } from "../i18n";
import { clearCursorSessionDetailCache } from "../lib/cursorSessionDetailCache";
import { resolveFilterPreset, viewHasSharedFilters, type FilterPreset } from "../lib/filterPresets";
import { conversationFocusFromSession } from "../lib/sessionEntryCopy";
import {
  REMOTE_SERVER_ANCHOR,
  SETTINGS_BUDGET_ANCHOR,
  SETTINGS_OFFICIAL_QUOTA_ANCHOR,
  SETTINGS_SCAN_PATHS_ANCHOR,
  SETTINGS_UNPRICED_ANCHOR,
} from "../lib/settingsTabs";
import {
  hashBelongsToView,
  hashForConversation,
  parseConversationFocus,
  parseWorktimeDay,
  replaceLocationHash,
  stripLocationHash,
  viewFromHash,
  worktimeHashForDay,
} from "../lib/viewHash";
import type { Filter, Grain, View } from "../types";
import { useAutoRefresh } from "./usage/useAutoRefresh";
import { useCatalogProgress } from "./usage/useCatalogProgress";
import { useCursorAccountAutoRefresh } from "./usage/useCursorAccountAutoRefresh";
import { useIdleCacheReclaim } from "./usage/useIdleCacheReclaim";
import { useTrayNavigation } from "./usage/useTrayNavigation";
import { tauriUsageBackend, type UsageBackend } from "./usage/usageBackend";
import { UsageViewController } from "./usage/usageViewController";

export { viewFromHash, views } from "../lib/viewHash";

export type UseUsageDataOptions = {
  backend?: UsageBackend;
  initialPreset?: string;
};

export function useUsageData(options: UseUsageDataOptions = {}) {
  const backend = options.backend ?? tauriUsageBackend;

  const [controller] = useState(
    () =>
      new UsageViewController({
        backend,
        initialView: viewFromHash(),
        initialPreset: options.initialPreset,
        initialConversationFocus: parseConversationFocus(window.location.hash),
        initialWorktimeDay: parseWorktimeDay(window.location.hash),
        onSyncLocationHash: replaceLocationHash,
        onClearSessionDetailCache: clearCursorSessionDetailCache,
      }),
  );

  const snapshot = useSyncExternalStore(controller.subscribe, controller.getSnapshot);

  const loadCatalogIssues = useCallback(() => backend.getConversationCatalogIssues(), [backend]);

  const { locale } = useI18n();
  const {
    catalogSyncing,
    catalogProgressPercent,
    beginUsageStage,
    publishUsageStatus,
    relocalizeUsage,
  } = useCatalogProgress({
    bumpSessionsRevision: controller.bumpSessionsRevision,
    setStatus: controller.setStatus,
    setConversationIssues: controller.setConversationIssues,
    loadCatalogIssues,
  });

  useEffect(() => {
    controller.setCatalogStatusHandlers({ beginUsageStage, publishUsageStatus, relocalizeUsage });
  }, [controller, beginUsageStage, publishUsageStatus, relocalizeUsage]);

  useEffect(() => {
    controller.relocalizeStatus();
  }, [controller, locale]);

  const { autoRefresh, setAutoRefresh } = useAutoRefresh(
    controller.runIngest,
    controller.reportError,
  );
  const { autoRefresh: cursorAccountAutoRefresh, setAutoRefresh: setCursorAccountAutoRefresh } =
    useCursorAccountAutoRefresh(controller.refreshCursorAccount);

  useEffect(() => {
    void controller.connectAndStart();
  }, [controller]);

  const handleTrayNavigate = useCallback(() => {
    void controller.consumePendingTrayNavigation().catch(controller.reportError);
  }, [controller]);

  useTrayNavigation(handleTrayNavigate);

  const handleResumeFromIdleReclaim = useCallback(() => {
    void controller.resumeFromIdleReclaim().catch(controller.reportError);
  }, [controller]);

  useIdleCacheReclaim({
    onReclaim: controller.reclaimIdleCaches,
    onResume: handleResumeFromIdleReclaim,
  });

  const navigate = useCallback(
    (next: View) => {
      if (!hashBelongsToView(window.location.hash, next)) {
        replaceLocationHash(next);
      }
      void controller.navigate(next).catch(controller.reportError);
    },
    [controller],
  );

  const setGrain = useCallback(
    (next: Grain) => {
      void controller.setGrain(next).catch(controller.reportError);
    },
    [controller],
  );

  const applyPreset = useCallback(
    (next: string, explicitRange?: { from: string | null; to: string | null }) => {
      void controller.applyPreset(next, explicitRange).catch(controller.reportError);
    },
    [controller],
  );

  const drillRange = useCallback(
    (from: string, to: string) => {
      void controller.drillRange(from, to).catch(controller.reportError);
    },
    [controller],
  );

  const popRange = useCallback(() => {
    void controller.popRange().catch(controller.reportError);
  }, [controller]);

  const applyFilter = useCallback(
    (next: Filter) => {
      void controller.applyFilter(next).catch(controller.reportError);
    },
    [controller],
  );

  const applyFilterScope = useCallback(
    (nextPreset: string, nextFilter: Filter, targetView?: View) => {
      const resolvedTarget =
        targetView ??
        (viewHasSharedFilters(controller.getSnapshot().view) ? undefined : "overview");
      if (resolvedTarget && !hashBelongsToView(window.location.hash, resolvedTarget)) {
        replaceLocationHash(resolvedTarget);
      }
      void controller
        .applyFilterScope(nextPreset, nextFilter, { targetView: resolvedTarget })
        .catch(controller.reportError);
    },
    [controller],
  );

  const applyFilterPreset = useCallback(
    (item: FilterPreset, now?: Date) => {
      const resolved = resolveFilterPreset(item, now);
      applyFilterScope(resolved.preset, resolved.filter);
    },
    [applyFilterScope],
  );

  const openConversations = useCallback(
    (session?: { id: string; source: string }) => {
      const focus = conversationFocusFromSession(session);
      controller.setConversationFocus(focus);
      replaceLocationHash(
        focus ? hashForConversation(focus.source, focus.session_id) : "conversations",
      );
      void controller.navigate("conversations").catch(controller.reportError);
    },
    [controller],
  );

  const openWorktime = useCallback(
    (day: string) => {
      const hash = worktimeHashForDay(day);
      if (!hash) {
        return;
      }
      controller.openWorktimeTarget(day);
      void controller.navigate("worktime").catch(controller.reportError);
    },
    [controller],
  );

  const openSettingsAnchor = useCallback(
    (anchor: string) => {
      const normalized = stripLocationHash(anchor);
      replaceLocationHash(normalized);
      if (controller.getSnapshot().view === "settings") {
        window.dispatchEvent(new Event("hashchange"));
      }
      void controller.navigate("settings").catch(controller.reportError);
    },
    [controller],
  );

  const openUnpricedDiagnosis = useCallback(() => {
    openSettingsAnchor(SETTINGS_UNPRICED_ANCHOR);
  }, [openSettingsAnchor]);

  const openRemoteServerSettings = useCallback(() => {
    openSettingsAnchor(REMOTE_SERVER_ANCHOR);
  }, [openSettingsAnchor]);

  const openScanPathSettings = useCallback(() => {
    openSettingsAnchor(SETTINGS_SCAN_PATHS_ANCHOR);
  }, [openSettingsAnchor]);

  const openBudgetSettings = useCallback(() => {
    openSettingsAnchor(SETTINGS_BUDGET_ANCHOR);
  }, [openSettingsAnchor]);

  const openOfficialQuotaSettings = useCallback(() => {
    openSettingsAnchor(SETTINGS_OFFICIAL_QUOTA_ANCHOR);
  }, [openSettingsAnchor]);

  return {
    ...snapshot,
    setOfficialQuota: controller.setOfficialQuota,
    setHiddenOfficialProviders: controller.setHiddenOfficialProviders,
    setPrices: controller.setPrices,
    setStatus: controller.setStatus,
    savePrices: controller.savePrices,
    invalidatePricing: controller.invalidatePricing,
    saveBudget: controller.saveBudget,
    reloadAfterRestore: controller.reloadAfterRestore,
    refreshCursorAccount: controller.refreshCursorAccount,
    refreshOfficialQuota: controller.refreshOfficialQuota,
    clearCursorAccountUsage: controller.clearCursorAccountUsage,
    cursorAccountAutoRefresh,
    setCursorAccountAutoRefresh,
    setGrain,
    catalogSyncing,
    catalogProgressPercent,
    autoRefresh,
    setAutoRefresh,
    navigate,
    applyPreset,
    drillRange,
    popRange,
    applyFilter,
    applyFilterScope,
    applyFilterPreset,
    openConversations,
    openSettingsAnchor,
    openRemoteServerSettings,
    openWorktime,
    openUnpricedDiagnosis,
    openScanPathSettings,
    openBudgetSettings,
    openOfficialQuotaSettings,
    clearConversationFocus: controller.clearConversationFocus,
    runIngest: controller.runIngest,
    runRebuild: controller.runRebuild,
    runPurgeArchived: controller.runPurgeArchived,
    reportError: controller.reportError,
  };
}
