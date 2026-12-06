import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { t } from "../i18n/index";
import { formatTokens, sourceLabel } from "../lib/format";
import type {
  AutoCompactGroup,
  AutoCompactPoint,
  CacheTtlLane,
  ConversationQuery,
  ParameterTuningReport,
} from "../types";

export function ParameterTuningPanel({ query }: { query: ConversationQuery }) {
  const queryKey = JSON.stringify(query);
  const [open, setOpen] = useState(false);
  const [requestKey, setRequestKey] = useState("");
  const [report, setReport] = useState<ParameterTuningReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (open && requestKey !== queryKey) {
    setRequestKey(queryKey);
    setReport(null);
    setError(null);
  }
  const loading = open && report === null && error === null;

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    invoke<ParameterTuningReport>("get_parameter_tuning_replay", { query })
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
  }, [open, query]);

  return (
    <section className="tuning-block" aria-label={t("参数调优回放")}>
      <h3>{t("参数调优回放")}</h3>
      <p>{t("按当前筛选，用本机记录估算缓存时长和压缩阈值。不会改外部配置。")}</p>
      {!open ? (
        <button type="button" className="tuning-run" onClick={() => setOpen(true)}>
          {t("计算回放")}
        </button>
      ) : null}
      {open && loading && !report ? <p className="muted">{t("读取中…")}</p> : null}
      {error ? (
        <div role="alert">
          <p>{t("无法读取参数调优回放")}</p>
          <p className="muted">{error}</p>
        </div>
      ) : null}
      {report ? <TuningBody report={report} /> : null}
    </section>
  );
}

function TuningBody({ report }: { report: ParameterTuningReport }) {
  return (
    <>
      <section className="tuning-lanes" aria-label={t("Prompt Cache 时长")}>
        <h4>{t("Prompt Cache 时长")}</h4>
        {report.cache_ttl.lanes.map((lane) => (
          <CacheLane key={lane.role} lane={lane} />
        ))}
      </section>
      <section aria-label={t("自动压缩")}>
        <h4>{t("自动压缩")}</h4>
        {report.auto_compact.length === 0 ? (
          <p className="muted" role="status">
            {t("没有可回放的逐轮提示")}
          </p>
        ) : (
          report.auto_compact.map((group) => (
            <CompactGroup key={`${group.source}:${group.model}`} group={group} />
          ))
        )}
      </section>
    </>
  );
}

function CacheLane({ lane }: { lane: CacheTtlLane }) {
  const title = lane.role === "main" ? t("主会话") : t("子代理");
  return (
    <section aria-label={title}>
      <h4>{title}</h4>
      {lane.recommendation === "insufficient" ? (
        <p role="status">{t("有效调用 {v0} 次，少于 50 次，样本不足", { v0: formatTokens(lane.call_count) })}</p>
      ) : (
        <>
          <p>{cacheAdvice(lane)}</p>
          <ul>
            <li>{t("≤5 分钟 {v0} 次", { v0: formatTokens(lane.pauses_within_5m) })}</li>
            <li>{t("5 分钟到 1 小时 {v0} 次", { v0: formatTokens(lane.pauses_5m_to_1h) })}</li>
            <li>{t("超过 1 小时 {v0} 次", { v0: formatTokens(lane.pauses_over_1h) })}</li>
            <li>{t("5 分钟加权 {v0}", { v0: formatWeight(lane.weighted_5m) })}</li>
            <li>{t("1 小时加权 {v0}", { v0: formatWeight(lane.weighted_1h) })}</li>
          </ul>
        </>
      )}
      {lane.fallback_5m ? <p>{t("5 分钟缓存写按 1.25× 回落")}</p> : null}
      {lane.fallback_1h ? <p>{t("1 小时缓存写按 2.0× 回落")}</p> : null}
    </section>
  );
}

function cacheAdvice(lane: CacheTtlLane): string {
  if (lane.recommendation === "use_5m") {
    return t("建议改用 5 分钟缓存");
  }
  if (lane.recommendation === "use_1h") {
    return t("建议改用 1 小时缓存");
  }
  return t("节省不足 3%，维持现状");
}

function CompactGroup({ group }: { group: AutoCompactGroup }) {
  return (
    <section aria-label={`${sourceLabel(group.source)} ${group.model}`}>
      <h4>
        {sourceLabel(group.source)} {group.model}
      </h4>
      {group.recommendation === "insufficient" ? (
        <p role="status">{t("有效调用 {v0} 次，少于 50 次，样本不足", { v0: formatTokens(group.call_count) })}</p>
      ) : null}
      {group.recommendation === "window_unknown" ? (
        <p role="status">{t("价目快照没有输入上限，无法扫描阈值")}</p>
      ) : null}
      {group.recommendation === "keep" ? <p>{t("节省不足 3%，维持现状")}</p> : null}
      {group.recommendation === "threshold" && group.recommended_threshold != null ? (
        <p>
          {t("建议把自动压缩阈值调到 {v0}，比现状省 {v1}%", {
            v0: formatTokens(group.recommended_threshold),
            v1: (group.savings_ratio * 100).toFixed(1),
          })}
        </p>
      ) : null}
      {group.call_count > 0 ? (
        <ul>
          <li>{t("基础上下文 {v0}", { v0: formatTokens(group.base_context_tokens) })}</li>
          <li>{t("单轮中位增长 {v0}", { v0: formatTokens(group.median_growth_tokens) })}</li>
          {group.compaction_peak_tokens != null ? (
            <li>{t("压缩峰值 {v0}", { v0: formatTokens(group.compaction_peak_tokens) })}</li>
          ) : null}
          {group.post_baseline_tokens != null ? (
            <li>{t("压缩后基线 {v0}", { v0: formatTokens(group.post_baseline_tokens) })}</li>
          ) : null}
          <li>{t("返工重读 {v0}", { v0: formatWeight(group.rework_tokens) })}</li>
          <li>{t("历史压缩 {v0} 次", { v0: formatTokens(group.observed_compactions) })}</li>
        </ul>
      ) : null}
      {!group.priced && group.points.length > 0 ? <p>{t("缺少输入单价，曲线按 token 计")}</p> : null}
      <TuningCurve points={group.points} />
    </section>
  );
}

function TuningCurve({ points }: { points: AutoCompactPoint[] }) {
  if (points.length === 0) {
    return null;
  }
  const width = 420;
  const height = 96;
  return (
    <svg
      className="tuning-curve"
      role="img"
      aria-label={t("加权成本与压缩次数")}
      viewBox={`0 0 ${width} ${height}`}
    >
      <polyline fill="none" stroke="currentColor" strokeWidth="1.5" points={poly(points.map((point) => point.weighted_cost), width, height)} />
      <polyline
        fill="none"
        stroke="currentColor"
        strokeWidth="1"
        strokeDasharray="3 3"
        points={poly(points.map((point) => point.compaction_count), width, height)}
      />
    </svg>
  );
}

function poly(values: number[], width: number, height: number): string {
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = max - min || 1;
  return values
    .map((value, index) => {
      const x = values.length === 1 ? width / 2 : (index / (values.length - 1)) * (width - 8) + 4;
      const y = height - 8 - ((value - min) / span) * (height - 16);
      return `${x},${y}`;
    })
    .join(" ");
}

function formatWeight(value: number): string {
  if (Math.abs(value - Math.round(value)) < 1e-6) {
    return formatTokens(Math.round(value));
  }
  return value.toFixed(1);
}

function errorText(reason: unknown): string {
  if (reason instanceof Error && reason.message.trim()) {
    return reason.message;
  }
  if (typeof reason === "string" && reason.trim()) {
    return reason;
  }
  return t("参数调优回放失败");
}
