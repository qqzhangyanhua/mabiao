import type { ReactNode } from "react";
import { t } from "../i18n/index";
import { HEALTH_TAG_META, healthScoreTone, healthTagLabel } from "../lib/behaviorPortrait";
import { formatPercent, formatTokens } from "../lib/format";
import type { ContextHealthTag, LeanStartMethod, SourceContextHealthDto } from "../types";
import { SourceLabel } from "./SourceIcon";

function formatScore(score: number | null): string {
  return score == null || !Number.isFinite(score) ? "—" : String(Math.round(score));
}

function renderTagText(tag: ContextHealthTag): string {
  const localized = healthTagLabel(tag);
  const english = HEALTH_TAG_META[tag].english;
  return localized === english ? english : `${localized} · ${english}`;
}

function LeanStartBadge({ method }: { method: LeanStartMethod | null }) {
  if (method === "first_turn_prompt_estimate") {
    return (
      <span
        className="portrait-method-badge is-estimate"
        title={t("缺少注入快照，按首轮 prompt 中位数 ÷ 模型上下文上限近似估算。")}
      >
        {t("首轮提示估算")}
      </span>
    );
  }
  if (method === "injected_snapshot") {
    return (
      <span
        className="portrait-method-badge is-measured"
        title={t("基于已缓存的上下文注入快照实测体积计算。")}
      >
        {t("注入快照实测")}
      </span>
    );
  }
  return null;
}

function DimensionMeter({
  label,
  score,
  detail,
  badge,
}: {
  label: string;
  score: number | null;
  detail: string;
  badge?: ReactNode;
}) {
  const tone = healthScoreTone(score);
  const width = score == null ? 0 : Math.max(0, Math.min(100, Math.round(score)));
  return (
    <div className="portrait-dim-row">
      <div className="portrait-dim-head">
        <span className="portrait-dim-label">
          {label}
          {badge}
        </span>
        <span className="portrait-dim-val">
          <span className="portrait-dim-detail">{detail}</span>
          <strong className={`portrait-dim-score is-${tone}`}>{formatScore(score)}</strong>
        </span>
      </div>
      <div className="portrait-dim-track" aria-hidden="true">
        <div className={`portrait-dim-fill is-${tone}`} style={{ width: `${width}%` }} />
      </div>
    </div>
  );
}

function paceDetail(item: SourceContextHealthDto): string {
  const parts: string[] = [];
  if (item.p90_peak_fill_ratio != null) {
    parts.push(`P90 ${formatPercent(item.p90_peak_fill_ratio)}`);
  }
  if (item.compaction_session_rate != null && item.compaction_session_rate > 0) {
    parts.push(`${t("压缩")} ${formatPercent(item.compaction_session_rate)}`);
  }
  return parts.length > 0 ? parts.join(" · ") : t("缺口径");
}

function reliabilityDetail(item: SourceContextHealthDto): string {
  if (item.tool_failure_rate == null) {
    return t("缺口径");
  }
  const okRate = Math.max(0, 1 - item.tool_failure_rate);
  return formatPercent(okRate);
}

export function BehaviorContextHealthSection({
  items,
}: {
  items: SourceContextHealthDto[];
}) {
  return (
    <section className="panel">
      <div className="panel-head">
        <div>
          <h2>{t("来源级上下文健康")}</h2>
          <p className="panel-note">
            {t("按 Cache、Lean start、Pace、Reliability 四个维度评分；缺维度时仅按可用维度重归一化，不判 0 分。不含 Cursor 账号用量。")}
          </p>
        </div>
      </div>

      {items.length === 0 ? (
        <p className="portrait-empty">{t("当前筛选下没有可评估的本地来源会话。")}</p>
      ) : (
        <div className="portrait-health-grid">
          {items.map((item) => {
            const overallTone = healthScoreTone(item.overall_score);
            const isRenormalized =
              item.available_dimensions > 0 &&
              item.available_dimensions < item.total_dimensions;
            return (
              <article
                key={item.source}
                className="portrait-health-card"
                data-source={item.source}
              >
                <div className="portrait-health-top">
                  <div className="portrait-health-source">
                    <SourceLabel source={item.source} size={18} />
                    <span className="portrait-note">
                      {t("{v0} 场会话 · 已索引 {v1}", {
                        v0: formatTokens(item.session_count),
                        v1: formatTokens(item.indexed_session_count),
                      })}
                    </span>
                  </div>
                  <div className={`portrait-health-score is-${overallTone}`}>
                    <span>{formatScore(item.overall_score)}</span>
                  </div>
                </div>

                {isRenormalized && (
                  <p className="portrait-health-renorm">
                    {t("基于 {available}/{total} 个可用维度重归一化", {
                      available: item.available_dimensions,
                      total: item.total_dimensions,
                    })}
                  </p>
                )}
                {item.available_dimensions === 0 && (
                  <p className="portrait-health-renorm">{t("暂无可用评分维度")}</p>
                )}

                <div className="portrait-health-dims">
                  <DimensionMeter
                    label="Cache"
                    score={item.cache_score}
                    detail={
                      item.cache_hit_rate == null
                        ? t("缺口径")
                        : formatPercent(item.cache_hit_rate)
                    }
                  />
                  <DimensionMeter
                    label="Lean start"
                    score={item.lean_start_score}
                    detail={
                      item.lean_start_ratio == null
                        ? t("缺口径")
                        : formatPercent(item.lean_start_ratio)
                    }
                    badge={<LeanStartBadge method={item.lean_start_method} />}
                  />
                  <DimensionMeter
                    label="Pace"
                    score={item.pace_score}
                    detail={paceDetail(item)}
                  />
                  <DimensionMeter
                    label="Reliability"
                    score={item.reliability_score}
                    detail={reliabilityDetail(item)}
                  />
                </div>

                {item.tags.length > 0 && (
                  <div className="portrait-health-tags">
                    {item.tags.map((tag) => (
                      <span
                        key={tag}
                        className={`portrait-health-tag is-${HEALTH_TAG_META[tag].tone}`}
                      >
                        {renderTagText(tag)}
                      </span>
                    ))}
                  </div>
                )}
              </article>
            );
          })}
        </div>
      )}
    </section>
  );
}
