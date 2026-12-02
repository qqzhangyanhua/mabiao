import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { SourcePresenceDto } from "../lib/sourcePresence";

export function useSourcePresence(presenceRevision: number): SourcePresenceDto | null {
  const [presence, setPresence] = useState<SourcePresenceDto | null>(null);
  useEffect(() => {
    let cancelled = false;
    void invoke<SourcePresenceDto>("detect_source_presence")
      .then((next) => {
        if (!cancelled) {
          setPresence(next);
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [presenceRevision]);
  return presence;
}
