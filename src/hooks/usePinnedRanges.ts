import { useCallback, useState } from "react";
import {
  readPinnedRanges,
  togglePinnedRange,
  unpinRange,
  writePinnedRanges,
  type PinnedRangeItem,
} from "../lib/pinnedRanges";

export type UsePinnedRangesResult = {
  pinnedRanges: PinnedRangeItem[];
  togglePin: (item: PinnedRangeItem) => void;
  unpin: (id: string) => void;
};

export function usePinnedRanges(storage?: Storage | null): UsePinnedRangesResult {
  const [pinnedRanges, setPinnedRanges] = useState<PinnedRangeItem[]>(() =>
    readPinnedRanges(storage),
  );

  const togglePin = useCallback(
    (item: PinnedRangeItem) => {
      setPinnedRanges((current) => {
        const next = togglePinnedRange(current, item);
        writePinnedRanges(next, storage);
        return next;
      });
    },
    [storage],
  );

  const unpin = useCallback(
    (id: string) => {
      setPinnedRanges((current) => {
        const next = unpinRange(current, id);
        if (next !== current) {
          writePinnedRanges(next, storage);
        }
        return next;
      });
    },
    [storage],
  );

  return { pinnedRanges, togglePin, unpin };
}
