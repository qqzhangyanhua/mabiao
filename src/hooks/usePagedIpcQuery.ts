import { invoke } from "@tauri-apps/api/core";
import { useEffect, useLayoutEffect, useRef, useState } from "react";

export function usePagedIpcQuery<T>({
  command,
  resetKey,
  enabled = true,
  emptyData,
  buildArgs,
  onError,
}: {
  command: string;
  resetKey: string;
  enabled?: boolean;
  emptyData: T;
  buildArgs: (page: number) => Record<string, unknown>;
  onError?: (error: unknown) => void;
}): {
  page: number;
  setPage: (page: number) => void;
  data: T;
  loading: boolean;
} {
  const [page, setPage] = useState(1);
  const [seenResetKey, setSeenResetKey] = useState(resetKey);
  const requestKey = `${resetKey}\n${page}`;
  const [seenRequestKey, setSeenRequestKey] = useState(requestKey);
  const [data, setData] = useState<T>(emptyData);
  const [loading, setLoading] = useState(enabled);
  const generationRef = useRef(0);
  const buildArgsRef = useRef(buildArgs);

  useLayoutEffect(() => {
    buildArgsRef.current = buildArgs;
  });

  if (seenResetKey !== resetKey) {
    setSeenResetKey(resetKey);
    setSeenRequestKey(`${resetKey}\n1`);
    setPage(1);
    setData(emptyData);
    setLoading(enabled);
  } else if (seenRequestKey !== requestKey) {
    setSeenRequestKey(requestKey);
    setLoading(enabled);
  }

  useEffect(() => {
    if (!enabled) {
      generationRef.current += 1;
      return;
    }
    const generation = ++generationRef.current;
    invoke<T>(command, buildArgsRef.current(page))
      .then((next) => {
        if (generation === generationRef.current) {
          setData(next);
        }
      })
      .catch((error: unknown) => {
        if (generation === generationRef.current) {
          onError?.(error);
        }
      })
      .finally(() => {
        if (generation === generationRef.current) {
          setLoading(false);
        }
      });
    return () => {
      generationRef.current += 1;
    };
  }, [command, enabled, page, resetKey, onError]);

  return { page, setPage, data, loading };
}
