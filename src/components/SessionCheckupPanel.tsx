import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import { conversationQueryFromFilter } from "../lib/conversationDisplay";
import type { Filter, SessionCheckupFinding, SessionCheckupKind, SessionCheckupReport } from "../types";
import { EmptyState } from "./EmptyState";
import { ParameterTuningPanel } from "./ParameterTuningPanel";
import { Spinner } from "./Spinner";
import { t } from "../i18n/index";

const GROUPS: { title: string; kinds: SessionCheckupKind[] }[] = [
  { title: "工具死循环 / 连续报错", kinds: ["tool_loop"] },
  { title: "缓存命中骤降", kinds: ["cache_drop"] },
  { title: "高推理零改动", kinds: ["high_reasoning_zero_edit"] },
  { title: "跨会话上下文噪音", kinds: ["context_noise", "unused_install"] },
];

export function SessionCheckupPanel({
  filter,
  search,
  toolNames,
  toolFailed,
  onOpen,
}: {
  filter: Filter;
  search: string;
  toolNames: string[];
  toolFailed: boolean;
  onOpen: (finding: SessionCheckupFinding) => void;
}) {
  const query = useMemo(
    () => ({
      ...conversationQueryFromFilter(filter),
      search: search.trim() ? search.trim() : null,
      tool_names: toolNames,
      tool_failed: toolFailed,
    }),
    [filter, search, toolNames, toolFailed],
  );
  const queryKey = JSON.stringify(query);
  const [requestKey, setRequestKey] = useState("");
  const [report, setReport] = useState<SessionCheckupReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (requestKey !== queryKey) {
    setRequestKey(queryKey);
    setReport(null);
    setError(null);
  }
  const loading = report === null && error === null;

  useEffect(() => {
    let cancelled = false;
    invoke<SessionCheckupReport>("get_session_checkup", { query })
      .then((next) => {
        if (!cancelled) {
          setReport(next);
          setError(null);
        }
      })
      .catch((reason: unknown) => {
        if (!cancelled) {
          setReport(null);
          setError(errorText(reason));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [query]);

  if (error && !report) {
    return (
      <section className="panel conversation-checkup">
        <div role="alert">
          <EmptyState icon="alertTriangle" tone="warn" title={t("无法读取会话体检")} hint={error} />
        </div>
        <ParameterTuningPanel query={query} />
      </section>
    );
  }

  return (
    <section className="panel conversation-checkup" aria-label={t("会话体检")}>
      {loading && !report ? (
        <p className="inline-loading">
          <Spinner size={12} />
          {t("读取中…")}</p>
      ) : null}
      {GROUPS.map((group) => {
        const findings = (report?.findings ?? []).filter((finding) =>
          group.kinds.includes(finding.kind),
        );
        return (
          <section key={group.title} className="conversation-checkup-group" aria-label={t(group.title)}>
            <h3>{t(group.title)}</h3>
            {findings.length === 0 ? (
              <p className="muted" role="status">
                {t("没有命中")}</p>
            ) : (
              <ul>
                {findings.map((finding) => (
                  <li key={`${finding.kind}:${finding.source}:${finding.session_id}:${finding.summary}`}>
                    <button type="button" className="conversation-checkup-hit" onClick={() => onOpen(finding)}>
                      <strong>{finding.session_title || finding.session_id}</strong>
                      <span>{finding.summary}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>
        );
      })}
      <ParameterTuningPanel query={query} />
    </section>
  );
}

function errorText(reason: unknown): string {
  if (reason instanceof Error) {
    return reason.message;
  }
  if (typeof reason === "string" && reason.trim()) {
    return reason;
  }
  return t("会话体检失败");
}
