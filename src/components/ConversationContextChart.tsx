import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { ReactECharts } from "../lib/echarts";
import { contextSeriesOption } from "../lib/contextSeriesChart";
import type { ConversationContextSeries } from "../types";

export function ConversationContextChart({
  source,
  sessionId,
  refreshKey,
}: {
  source: string;
  sessionId: string;
  refreshKey: string;
}) {
  const [series, setSeries] = useState<ConversationContextSeries | null>(null);
  const generationRef = useRef(0);

  useEffect(() => {
    const generation = ++generationRef.current;
    invoke<ConversationContextSeries>("get_conversation_context_series", {
      source,
      sessionId,
    })
      .then((next) => {
        if (generation !== generationRef.current || !next || !Array.isArray(next.turns)) {
          return;
        }
        setSeries(next);
      })
      .catch(() => {});
    return () => {
      generationRef.current += 1;
    };
  }, [source, sessionId, refreshKey]);

  const option = series ? contextSeriesOption(series) : null;
  if (!option) {
    return null;
  }
  return (
    <div className="conversation-context-chart">
      <ReactECharts option={option} style={{ height: "100%", width: "100%" }} />
    </div>
  );
}
