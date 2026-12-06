import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { t } from "../i18n/index";
import {
  computeContextHeadroom,
  contextSeriesOption,
  formatContextHeadroom,
} from "../lib/contextSeriesChart";
import { ReactECharts } from "../lib/echarts";
import { formatCompact } from "../lib/format";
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
  const sessionKey = `${source}:${sessionId}`;
  const [loaded, setLoaded] = useState<{
    sessionKey: string;
    series: ConversationContextSeries;
  } | null>(null);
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
        setLoaded({ sessionKey, series: next });
      })
      .catch(() => {});
    return () => {
      generationRef.current += 1;
    };
  }, [source, sessionId, sessionKey, refreshKey]);

  const series = loaded?.sessionKey === sessionKey ? loaded.series : null;
  const option = series ? contextSeriesOption(series) : null;
  const headroom = series ? computeContextHeadroom(series) : null;
  if (!option || !headroom) {
    return null;
  }
  const display = formatContextHeadroom(headroom);
  const ratioText =
    headroom.maxInputTokens != null && headroom.currentPercent != null
      ? `${formatCompact(headroom.currentTokens)} / ${formatCompact(headroom.maxInputTokens)} (${Math.round(headroom.currentPercent)}%)`
      : null;

  return (
    <section className="conversation-context-chart-card" aria-label={t("上下文水位")}>
      <header className="conversation-context-chart-head">
        <div className="conversation-context-chart-title">
          <h4>{t("上下文水位")}</h4>
          {headroom.model ? (
            <span className="conversation-context-chart-model">{headroom.model}</span>
          ) : null}
          {ratioText ? (
            <span className="conversation-context-chart-ratio muted">{ratioText}</span>
          ) : null}
        </div>
        <div className="conversation-context-headroom">
          <span className={`conversation-context-headroom-badge tone-${display.tone}`}>
            {display.badge}
          </span>
          <span className="conversation-context-headroom-detail muted">{display.detail}</span>
        </div>
      </header>
      <div className="conversation-context-chart">
        <ReactECharts option={option} style={{ height: "100%", width: "100%" }} />
      </div>
    </section>
  );
}
