import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import type { ConversationEventCategory, ConversationEventSearchHit } from "../types";
import { conversationKey } from "./conversationCache";
import { stepSearchHitIndex } from "./conversationEventSearch";
import { humanStatus } from "./format";

export function useConversationEventSearch({
  source,
  sessionId,
  category,
  debounceMs = 120,
}: {
  source: string;
  sessionId: string;
  category: ConversationEventCategory;
  debounceMs?: number;
}) {
  const sessionKey = conversationKey({ source, session_id: sessionId });
  const scopeKey = `${sessionKey}:${category}`;
  const [trackedSession, setTrackedSession] = useState(sessionKey);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<ConversationEventSearchHit[]>([]);
  const [activeIndex, setActiveIndex] = useState(-1);
  const [jumpToken, setJumpToken] = useState(0);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loadedKey, setLoadedKey] = useState<string | null>(null);

  const generation = useRef(0);
  const timerRef = useRef<number | null>(null);
  const pendingQueryRef = useRef<string | null>(null);
  const lastSearchedCategoryRef = useRef<ConversationEventCategory>(category);

  if (trackedSession !== sessionKey) {
    setTrackedSession(sessionKey);
    setQuery("");
    setHits([]);
    setActiveIndex(-1);
    setSearching(false);
    setError(null);
    setLoadedKey(null);
  }

  const cancelTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    pendingQueryRef.current = null;
  }, []);

  const executeSearch = useCallback(
    (trimmed: string, expectedKey: string) => {
      cancelTimer();
      const request = ++generation.current;
      setSearching(true);
      setError(null);
      void invoke<ConversationEventSearchHit[]>("search_conversation_events", {
        source,
        sessionId,
        query: trimmed,
        category,
      })
        .then((nextHits) => {
          if (generation.current !== request) {
            return;
          }
          setHits(nextHits);
          setActiveIndex(nextHits.length > 0 ? 0 : -1);
          if (nextHits.length > 0) {
            setJumpToken((token) => token + 1);
          }
          setLoadedKey(expectedKey);
          setSearching(false);
          setError(null);
        })
        .catch((caught: unknown) => {
          if (generation.current !== request) {
            return;
          }
          setHits([]);
          setActiveIndex(-1);
          setLoadedKey(expectedKey);
          setSearching(false);
          setError(humanStatus(caught));
        });
    },
    [cancelTimer, category, sessionId, source],
  );

  const trimmedQuery = query.trim();
  const resultKey = `${scopeKey}\0${trimmedQuery}`;

  useEffect(() => {
    const categoryChanged = lastSearchedCategoryRef.current !== category;
    lastSearchedCategoryRef.current = category;
    cancelTimer();
    if (!trimmedQuery) {
      generation.current += 1;
      return;
    }
    if (categoryChanged || debounceMs <= 0) {
      executeSearch(trimmedQuery, resultKey);
      return;
    }
    pendingQueryRef.current = trimmedQuery;
    timerRef.current = window.setTimeout(() => {
      executeSearch(trimmedQuery, resultKey);
    }, debounceMs);
    return () => {
      cancelTimer();
    };
  }, [cancelTimer, category, debounceMs, executeSearch, resultKey, trimmedQuery]);

  const keyMatches = trimmedQuery.length > 0 && loadedKey === resultKey;
  const visibleHits = keyMatches ? hits : [];
  const visibleActiveIndex = keyMatches ? activeIndex : -1;
  const activeHit =
    visibleActiveIndex >= 0 && visibleActiveIndex < visibleHits.length
      ? visibleHits[visibleActiveIndex]
      : null;
  const visibleSearching = trimmedQuery.length > 0 && (searching || loadedKey !== resultKey);
  const visibleError = keyMatches ? error : null;

  const step = useCallback(
    (delta: 1 | -1) => {
      if (pendingQueryRef.current) {
        executeSearch(pendingQueryRef.current, resultKey);
        return;
      }
      if (visibleHits.length === 0) {
        return;
      }
      setActiveIndex((current) => stepSearchHitIndex(current, visibleHits.length, delta));
      setJumpToken((token) => token + 1);
    },
    [executeSearch, resultKey, visibleHits.length],
  );

  const goNext = useCallback(() => step(1), [step]);
  const goPrev = useCallback(() => step(-1), [step]);

  const clear = useCallback(() => {
    cancelTimer();
    generation.current += 1;
    setQuery("");
    setHits([]);
    setActiveIndex(-1);
    setSearching(false);
    setError(null);
    setLoadedKey(null);
  }, [cancelTimer]);

  return {
    query,
    setQuery,
    trimmedQuery,
    hasQuery: trimmedQuery.length > 0,
    hits: visibleHits,
    activeIndex: visibleActiveIndex,
    activeHit,
    jumpToken,
    searching: visibleSearching,
    error: visibleError,
    goNext,
    goPrev,
    clear,
  };
}
