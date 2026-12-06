import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { formatCompact, formatHoursMinutes, formatTokens } from "../lib/format";
import type { BehaviorPortraitDto, Filter } from "../types";
import { KpiCard } from "./Kpi";
import { t } from "../i18n/index";

const WEEKDAYS = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"] as const;

const EMPTY: BehaviorPortraitDto = {
  active_minutes: 0,
  heatmap_minutes: Array.from({ length: 168 }, () => 0),
  busiest_weekday: null,
  busiest_hour: null,
  busiest_minutes: 0,
  streak_days: 0,
  session_count: 0,
  session_token_median: null,
  session_token_p90: null,
};

function formatSessionTokens(value: number | null): string {
  return value == null ? "—" : formatCompact(Math.round(value));
}

function heatLevel(minutes: number, max: number): number {
  if (minutes <= 0 || max <= 0) {
    return 0;
  }
  const ratio = minutes / max;
  if (ratio > 0.75) return 4;
  if (ratio > 0.5) return 3;
  if (ratio > 0.25) return 2;
  return 1;
}

function busiestLabel(data: BehaviorPortraitDto): string {
  const weekday = data.busiest_weekday;
  const hour = data.busiest_hour;
  const label = weekday == null ? undefined : WEEKDAYS[weekday];
  if (label == null || hour == null || data.busiest_minutes <= 0) {
    return t("当前筛选下没有活跃时段");
  }
  return t("最忙是{weekday} {hour}，约 {minutes} 分钟", {
    weekday: t(label),
    hour: `${String(hour).padStart(2, "0")}:00`,
    minutes: Math.round(data.busiest_minutes),
  });
}

export function BehaviorPortrait({
  filter,
  revision,
  onError,
}: {
  filter: Filter;
  revision: string;
  onError?: (error: unknown) => void;
}) {
  const [data, setData] = useState<BehaviorPortraitDto>(EMPTY);
  useEffect(() => {
    let cancelled = false;
    invoke<BehaviorPortraitDto>("get_behavior_portrait", { filter })
      .then((dto) => {
        if (!cancelled) setData(dto);
      })
      .catch((error: unknown) => {
        if (!cancelled) onError?.(error);
      });
    return () => {
      cancelled = true;
    };
  }, [filter, revision, onError]);

  const maxMinutes = Math.max(0, ...data.heatmap_minutes);
  return (
    <>
      <p className="portrait-note">
        {t("只统计本机消耗记录，不含 Cursor 账号用量，已排除子代理会话。")}
      </p>
      <section className="kpi-row kpi-row-4">
        <KpiCard
          icon="clock"
          tone="green"
          label={t("5 分钟活跃时长")}
          info={t(
            "相邻两次调用间隔不超过 5 分钟才计入。重叠时段只计一次，子代理会话已排除。会话总跨度里的空闲不算。",
          )}
          value={formatHoursMinutes(data.active_minutes)}
        />
        <KpiCard
          icon="daily"
          tone="cyan"
          label={t("最长连续活跃天数")}
          info={t("按本地日历日连续计算，中间断一天就重新计数。")}
          value={formatTokens(data.streak_days)}
        />
        <KpiCard
          icon="sessions"
          tone="purple"
          label={t("会话 Token 中位数")}
          info={t("同一会话的 Token 合计后取中位，长尾大会话不会把中位拉高。")}
          hint={`${formatTokens(data.session_count)} ${t("个去重会话")}`}
          value={formatSessionTokens(data.session_token_median)}
        />
        <KpiCard
          icon="trend"
          tone="orange"
          label={t("会话 Token P90")}
          info={t("同一会话的 Token 合计后的 P90，比平均数更抗长尾。")}
          value={formatSessionTokens(data.session_token_p90)}
        />
      </section>
      <section className="panel">
        <div className="panel-head">
          <div>
            <h2>{t("7×24 活跃热力")}</h2>
            <p className="panel-note">{t("按本地星期和小时累计 5 分钟活跃时长。颜色越深越忙。")}</p>
          </div>
          <p className="portrait-note">{busiestLabel(data)}</p>
        </div>
        <div className="portrait-heat" role="img" aria-label={t("7×24 活跃热力")}>
          <div className="portrait-heat-hours" aria-hidden="true">
            <span />
            {Array.from({ length: 24 }, (_, hour) => (
              <span key={hour}>{hour % 6 === 0 ? hour : ""}</span>
            ))}
          </div>
          {WEEKDAYS.map((label, weekday) => (
            <div className="portrait-heat-row" key={label}>
              <span className="portrait-heat-day">{t(label)}</span>
              {Array.from({ length: 24 }, (_, hour) => {
                const minutes = data.heatmap_minutes[weekday * 24 + hour] ?? 0;
                const level = heatLevel(minutes, maxMinutes);
                const className = level === 0 ? "heat-cell" : `heat-cell heat-${level}`;
                return (
                  <span
                    key={hour}
                    className={className}
                    title={`${t(label)} ${String(hour).padStart(2, "0")}:00`}
                  />
                );
              })}
            </div>
          ))}
        </div>
      </section>
    </>
  );
}
