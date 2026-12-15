import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { t } from "../i18n/index";
import type {
  ConversationQuery,
  ConversationSessionRow,
  MoveSessionsToTrashResult,
  RestoreTrashedSessionResult,
  SessionTrashEligibility,
  SessionTrashListDto,
  SessionTrashQuickSelectResult,
  SessionTrashTargetRef,
  TrashedSessionDto,
} from "../types";
import { humanStatus } from "./format";
import {
  formatSkippedSummary,
  sessionTrashKey,
  togglePageSelection,
  toggleSessionSelection,
} from "./sessionTrash";

export function useSessionTrash({
  revision,
  rows,
  catalogQuery,
  onMutated,
  onError,
}: {
  revision: number;
  rows: readonly ConversationSessionRow[];
  catalogQuery: ConversationQuery;
  onMutated: () => void;
  onError?: (error: unknown) => void;
}) {
  const [trashList, setTrashList] = useState<SessionTrashListDto | null>(null);
  const [listTick, setListTick] = useState(0);
  const listRequestKey = `${revision}|${listTick}`;
  const [loadedListKey, setLoadedListKey] = useState<string>("");
  const [trashError, setTrashError] = useState<string | null>(null);
  const [selectionMode, setSelectionMode] = useState(false);
  const [selectedMap, setSelectedMap] = useState<Map<string, SessionTrashTargetRef>>(
    () => new Map(),
  );
  const [inspectedByKey, setInspectedByKey] = useState<Map<string, SessionTrashEligibility>>(
    () => new Map(),
  );
  const [quickSelectBusy, setQuickSelectBusy] = useState(false);
  const [quickSelectNotice, setQuickSelectNotice] = useState<string | null>(null);
  const [catalogNotice, setCatalogNotice] = useState<string | null>(null);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [restoringKey, setRestoringKey] = useState<string | null>(null);
  const [restoreNotice, setRestoreNotice] = useState<string | null>(null);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const listGen = useRef(0);
  const inspectGen = useRef(0);
  const quickSelectGen = useRef(0);

  const trashLoading = loadedListKey !== listRequestKey;

  const reloadTrashList = useCallback(() => {
    setListTick((tick) => tick + 1);
  }, []);

  useEffect(() => {
    const gen = ++listGen.current;
    void invoke<SessionTrashListDto>("list_session_trash")
      .then((data) => {
        if (gen === listGen.current) {
          setTrashList(data);
          setTrashError(null);
          setLoadedListKey(listRequestKey);
        }
      })
      .catch((caught: unknown) => {
        if (gen === listGen.current) {
          setTrashError(humanStatus(caught));
          setLoadedListKey(listRequestKey);
        }
      });
  }, [listRequestKey]);

  const rowTargetsKey = useMemo(
    () => rows.map((row) => `${row.source}\u0000${row.session_id}`).join("\n"),
    [rows],
  );

  useEffect(() => {
    if (!selectionMode || rows.length === 0) {
      return;
    }
    const gen = ++inspectGen.current;
    const targets: SessionTrashTargetRef[] = rows.map((row) => ({
      source: row.source,
      session_id: row.session_id,
    }));
    void invoke<SessionTrashEligibility[]>("inspect_sessions_trash_eligibility", { targets })
      .then((items) => {
        if (gen !== inspectGen.current) {
          return;
        }
        const next = new Map<string, SessionTrashEligibility>();
        for (const item of items) {
          next.set(sessionTrashKey(item), item);
        }
        setInspectedByKey(next);
      })
      .catch(() => undefined);
    // rowTargetsKey 与当前页 rows 一一对应，只在页内会话列表变动时重查活跃写入与锁。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectionMode, rowTargetsKey, revision]);

  const disabledSourceReasons = useMemo(
    () => trashList?.disabled_source_reasons ?? {},
    [trashList],
  );

  const toggleSelectionMode = useCallback(() => {
    setSelectionMode((active) => {
      if (active) {
        setSelectedMap(new Map());
        setQuickSelectNotice(null);
        setPreviewOpen(false);
      }
      setCatalogNotice(null);
      return !active;
    });
  }, []);

  const toggleRow = useCallback((row: ConversationSessionRow) => {
    setSelectedMap((current) =>
      toggleSessionSelection(current, { source: row.source, session_id: row.session_id }),
    );
  }, []);

  const togglePage = useCallback(() => {
    setSelectedMap((current) =>
      togglePageSelection(current, rows, disabledSourceReasons, inspectedByKey),
    );
  }, [rows, disabledSourceReasons, inspectedByKey]);

  const clearSelection = useCallback(() => {
    setSelectedMap(new Map());
    setQuickSelectNotice(null);
  }, []);

  const quickSelectLowToken = useCallback(
    async (maxTokens: number, label: string) => {
      const gen = ++quickSelectGen.current;
      setQuickSelectBusy(true);
      setQuickSelectNotice(null);
      setCatalogNotice(null);
      try {
        const result = await invoke<SessionTrashQuickSelectResult>(
          "select_low_token_sessions_for_trash",
          {
            query: catalogQuery,
            maxTokens,
          },
        );
        if (gen !== quickSelectGen.current) {
          return;
        }
        const next = new Map<string, SessionTrashTargetRef>();
        for (const item of result.eligible) {
          next.set(sessionTrashKey(item), { source: item.source, session_id: item.session_id });
        }
        setSelectedMap(next);
        const base =
          result.eligible.length > 0
            ? t("已快选 {v0} 场 {v1} 会话", { v0: result.eligible.length, v1: label })
            : t("当前筛选下没有可移入的 {v0} 纯文件会话", { v0: label });
        const skippedText = formatSkippedSummary(result.skipped);
        const truncatedText = result.truncated
          ? t("（仅扫描前 2000 条匹配会话，可缩小筛选范围后继续）")
          : "";
        setQuickSelectNotice(
          [base, skippedText].filter(Boolean).join("；") + truncatedText,
        );
      } catch (caught: unknown) {
        if (gen === quickSelectGen.current) {
          setQuickSelectNotice(humanStatus(caught));
          onError?.(caught);
        }
      } finally {
        if (gen === quickSelectGen.current) {
          setQuickSelectBusy(false);
        }
      }
    },
    [catalogQuery, onError],
  );

  const selectedTargets = useMemo(() => [...selectedMap.values()], [selectedMap]);

  const handleMoveCompleted = useCallback(
    (result: MoveSessionsToTrashResult) => {
      setPreviewOpen(false);
      setSelectionMode(false);
      setSelectedMap(new Map());
      setQuickSelectNotice(null);
      setCatalogNotice(
        t("已将 {v0} 场会话移入回收站，历史消耗记录完整保留。", { v0: result.moved_count }),
      );
      reloadTrashList();
      onMutated();
    },
    [reloadTrashList, onMutated],
  );

  const restoreEntry = useCallback(
    async (entry: TrashedSessionDto) => {
      const key = `${entry.source}/${entry.entry_id}`;
      setRestoringKey(key);
      setRestoreError(null);
      setRestoreNotice(null);
      try {
        const result = await invoke<RestoreTrashedSessionResult>("restore_session_from_trash", {
          source: entry.source,
          entryId: entry.entry_id,
        });
        setRestoreNotice(
          t("已恢复会话 {v0} 并完成重新摄取对账（零双计）。", { v0: result.session_id }),
        );
        reloadTrashList();
        onMutated();
      } catch (caught: unknown) {
        const message = humanStatus(caught);
        setRestoreError(message);
        onError?.(caught);
      } finally {
        setRestoringKey(null);
      }
    },
    [reloadTrashList, onMutated, onError],
  );

  const openTrashDir = useCallback(async () => {
    setRestoreError(null);
    try {
      await invoke("open_session_trash_dir");
    } catch (caught: unknown) {
      const message = humanStatus(caught);
      setRestoreError(message);
      onError?.(caught);
    }
  }, [onError]);

  return {
    entries: trashList?.entries ?? [],
    trashCount: trashList?.entries.length ?? 0,
    trashRoot: trashList?.trash_root ?? "",
    trashLoading,
    trashError,
    disabledSourceReasons,
    inspectedByKey,
    selectionMode,
    selectedMap,
    selectedTargets,
    quickSelectBusy,
    quickSelectNotice,
    catalogNotice,
    previewOpen,
    restoringKey,
    restoreNotice,
    restoreError,
    toggleSelectionMode,
    toggleRow,
    togglePage,
    clearSelection,
    quickSelectLowToken,
    openPreview: () => setPreviewOpen(true),
    closePreview: () => setPreviewOpen(false),
    handleMoveCompleted,
    restoreEntry,
    openTrashDir,
    reloadTrashList,
  };
}
