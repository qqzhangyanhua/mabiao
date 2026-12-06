import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { ConversationIndexProgressDto } from "../types";
import { humanStatus } from "./format";
import {
  createEwmaByteRate,
  estimateRemainingSeconds,
  PROGRESS_REVEAL_DELAY_MS,
  recordByteProgress,
  type EwmaByteRateState,
} from "./progressEta";

const POLL_MS = 2000;

export type ConversationIndexProgressState = {
  progress: ConversationIndexProgressDto | null;
  visible: boolean;
  etaSeconds: number | null;
  error: string | null;
};

const INITIAL_STATE: ConversationIndexProgressState = {
  progress: null,
  visible: false,
  etaSeconds: null,
  error: null,
};

export function useConversationIndexProgress(
  revision: number,
): ConversationIndexProgressState {
  const [state, setState] = useState<ConversationIndexProgressState>(INITIAL_STATE);

  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let ewma: EwmaByteRateState | null = null;

    async function loadProgress() {
      try {
        const next = await invoke<ConversationIndexProgressDto>("get_conversation_index_progress");
        if (cancelled) {
          return;
        }
        const incomplete = next.total > 0 && next.indexed < next.total;
        if (!incomplete) {
          ewma = null;
          setState({
            progress: next,
            visible: false,
            etaSeconds: null,
            error: null,
          });
          return;
        }

        const now = Date.now();
        const bytesDone = next.bytes_done ?? 0;
        const bytesTotal = next.bytes_total ?? 0;
        if (ewma === null) {
          ewma = createEwmaByteRate(now, bytesDone);
        } else {
          ewma = recordByteProgress(ewma, bytesDone, now);
        }

        const elapsed = now - ewma.startedAtMs;
        const visible = elapsed >= PROGRESS_REVEAL_DELAY_MS;
        const etaSeconds = visible
          ? estimateRemainingSeconds(ewma, bytesDone, bytesTotal, now)
          : null;
        setState({
          progress: next,
          visible,
          etaSeconds,
          error: null,
        });

        const nextDelay = visible ? POLL_MS : Math.max(1, PROGRESS_REVEAL_DELAY_MS - elapsed);
        timer = setTimeout(() => {
          void loadProgress();
        }, nextDelay);
      } catch (caught: unknown) {
        if (!cancelled) {
          setState({
            progress: null,
            visible: false,
            etaSeconds: null,
            error: humanStatus(caught),
          });
        }
      }
    }

    void loadProgress();
    return () => {
      cancelled = true;
      if (timer !== undefined) {
        clearTimeout(timer);
      }
    };
  }, [revision]);

  return state;
}
