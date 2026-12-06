import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import type {
  CatalogSortKey,
  ConversationCatalogExportRow,
  ConversationPage,
  Filter,
  SortDir,
} from "../types";
import { CATALOG_PAGE_SIZE } from "./conversationCatalogItems";
import {
  GROUPED_CATALOG_PAGE_SIZE,
  type CatalogViewMode,
} from "./conversationCatalogGrouping";
import { catalogExportRows } from "./conversationCatalogExport";
import { catalogSortFields, nextCatalogSort } from "./conversationCatalogSort";
import { humanStatus } from "./format";
import { useConversationIndexProgress } from "./useConversationIndexProgress";
import type { TokenDisplayBasis } from "./tokenDisplayBasis";

function catalogQueryKey(
  filter: Filter,
  search: string,
  toolNames: string[],
  toolFailed: boolean,
  sortBy: CatalogSortKey,
  sortDir: SortDir,
  sortExplicit: boolean,
  viewMode: CatalogViewMode,
  tokenBasis: TokenDisplayBasis,
): string {
  return JSON.stringify({
    search,
    toolNames,
    toolFailed,
    sortBy,
    sortDir,
    sortExplicit,
    viewMode,
    tokenBasis,
    sources: filter.sources,
    projects: filter.projects,
    models: filter.models,
    providers: filter.providers,
    from: filter.from,
    to: filter.to,
  });
}

export function useConversationCatalog({
  filter,
  revision,
  onError,
  tokenBasis = "with_cache",
}: {
  filter: Filter;
  revision: number;
  onError?: (error: unknown) => void;
  tokenBasis?: TokenDisplayBasis;
}) {
  const [searchInput, setSearchInput] = useState("");
  const [search, setSearch] = useState("");
  const [toolNames, setToolNames] = useState<string[]>([]);
  const [toolFailed, setToolFailed] = useState(false);
  const [toolNameOptions, setToolNameOptions] = useState<string[]>([]);
  const [sortBy, setSortBy] = useState<CatalogSortKey>("ended_at");
  const [sortDir, setSortDir] = useState<SortDir>("desc");
  const [sortExplicit, setSortExplicit] = useState(false);
  const [viewMode, setViewMode] = useState<CatalogViewMode>("list");
  const [page, setPage] = useState(1);
  const pageSize = viewMode === "grouped" ? GROUPED_CATALOG_PAGE_SIZE : CATALOG_PAGE_SIZE;
  const [reloadTick, setReloadTick] = useState(0);
  const [pageData, setPageData] = useState<ConversationPage>({ rows: [], total: 0 });
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const {
    progress: indexProgress,
    visible: indexProgressVisible,
    etaSeconds: indexEtaSeconds,
  } = useConversationIndexProgress(revision);
  const catalogGeneration = useRef(0);
  const toolNamesGeneration = useRef(0);
  const queryKey = catalogQueryKey(
    filter,
    search,
    toolNames,
    toolFailed,
    sortBy,
    sortDir,
    sortExplicit,
    viewMode,
    tokenBasis,
  );
  const [seenQueryKey, setSeenQueryKey] = useState(queryKey);
  if (seenQueryKey !== queryKey) {
    setSeenQueryKey(queryKey);
    setPage(1);
  }
  const requestKey = `${queryKey}|${page}|${revision}|${reloadTick}`;
  const [seenRequestKey, setSeenRequestKey] = useState("");
  if (seenRequestKey !== requestKey) {
    setSeenRequestKey(requestKey);
    setLoading(true);
    setError(null);
  }

  useEffect(() => {
    const timer = window.setTimeout(() => setSearch(searchInput.trim()), 300);
    return () => window.clearTimeout(timer);
  }, [searchInput]);

  useEffect(() => {
    const generation = ++catalogGeneration.current;
    invoke<ConversationPage>("get_conversation_sessions_page", {
      query: {
        search: search || null,
        page,
        page_size: pageSize,
        sources: filter.sources,
        projects: filter.projects,
        models: filter.models,
        providers: filter.providers,
        from: filter.from,
        to: filter.to,
        tool_names: toolNames,
        tool_failed: toolFailed,
        token_basis: tokenBasis,
        ...catalogSortFields(sortBy, sortDir, sortExplicit),
      },
    })
      .then((result) => {
        if (generation === catalogGeneration.current) {
          setPageData(result);
        }
      })
      .catch((caught: unknown) => {
        if (generation === catalogGeneration.current) {
          setError(humanStatus(caught));
          onError?.(caught);
        }
      })
      .finally(() => {
        if (generation === catalogGeneration.current) {
          setLoading(false);
        }
      });
  }, [
    filter,
    revision,
    search,
    page,
    pageSize,
    reloadTick,
    toolNames,
    toolFailed,
    sortBy,
    sortDir,
    sortExplicit,
    tokenBasis,
    onError,
  ]);

  const loadExportRows = useCallback(async () => {
    const rows = await invoke<ConversationCatalogExportRow[]>("get_conversation_catalog_export", {
      query: {
        search: search || null,
        sources: filter.sources,
        projects: filter.projects,
        models: filter.models,
        providers: filter.providers,
        from: filter.from,
        to: filter.to,
        tool_names: toolNames,
        tool_failed: toolFailed,
        ...catalogSortFields(sortBy, sortDir, sortExplicit),
      },
    });
    return catalogExportRows(rows);
  }, [filter, search, toolNames, toolFailed, sortBy, sortDir, sortExplicit]);

  useEffect(() => {
    const generation = ++toolNamesGeneration.current;
    invoke<string[]>("get_conversation_tool_names", {
      query: {
        sources: filter.sources,
        projects: filter.projects,
        models: filter.models,
        providers: filter.providers,
        from: filter.from,
        to: filter.to,
      },
    })
      .then((names) => {
        if (generation === toolNamesGeneration.current) {
          setToolNameOptions(names);
        }
      })
      .catch((caught: unknown) => {
        if (generation === toolNamesGeneration.current) {
          onError?.(caught);
        }
      });
  }, [filter, revision, onError]);

  return {
    searchInput,
    setSearchInput,
    search,
    setSearch,
    toolNames,
    setToolNames,
    toolFailed,
    setToolFailed,
    toolNameOptions,
    sortBy,
    sortDir,
    sortExplicit,
    viewMode,
    setViewMode,
    pageSize,
    setSort: (column: CatalogSortKey) => {
      const next = nextCatalogSort(sortBy, sortDir, column, sortExplicit);
      setSortBy(next.sortBy);
      setSortDir(next.sortDir);
      setSortExplicit(true);
    },
    loadExportRows,
    page,
    setPage,
    pageData,
    loading,
    error,
    indexProgress,
    indexProgressVisible,
    indexEtaSeconds,
    reload: () => setReloadTick((tick) => tick + 1),
  };
}
