import { useState } from "react";
import { peekTrendSessionReturn } from "./trendSessionReturn";

/** 下次挂载时用一次快照里的搜索和页码。面板关掉后不再套用。 */
export function useTrendSessionSeed(bucket: string | null): {
  initialSearch: string;
  initialPage: number;
} {
  const restored = useState(() => peekTrendSessionReturn())[0];
  const [seedLive, setSeedLive] = useState(restored != null);
  if (bucket == null && seedLive) {
    setSeedLive(false);
  }
  const seed = seedLive && restored?.bucket === bucket ? restored : null;
  return {
    initialSearch: seed?.search ?? "",
    initialPage: seed?.page ?? 1,
  };
}
