import {
  formatCompact,
  formatHoursMinutes,
  formatRatio,
  formatTokens,
  formatUsd,
} from "../lib/format";
import { timelineDayCost, timelineDaySparks } from "../lib/workTimelineWeek";
import type { WorkTimelineDto } from "../types";
import { KpiCard } from "./Kpi";
import { t } from "../i18n/index";

export function WorkTimelineKpis({ data }: { data: WorkTimelineDto | null }) {
  const segments = data?.segments ?? [];
  const cost = timelineDayCost(segments);
  const sparks = timelineDaySparks(segments);
  return (
    <div className="kpi-row worktime-kpis">
      <KpiCard
        icon="tokens"
        tone="purple"
        label={t("当日 Token 总消耗")}
        info={t("只统计落在这一天的消耗记录")}
        value={formatCompact(data?.total_tokens ?? 0)}
        spark={sparks.tokens}
      />
      <KpiCard
        icon="cost"
        tone="orange"
        label={t("当日费用")}
        info={t("当天片段费用合计，没有金额时显示 —")}
        value={formatUsd(cost, cost == null)}
        spark={sparks.cost}
      />
      <KpiCard
        icon="sessions"
        tone="cyan"
        label={t("工作片段数")}
        value={formatTokens(data?.segment_count ?? 0)}
      />
      <KpiCard
        icon="chat"
        tone="green"
        label={t("对话轮次")}
        value={formatTokens(data?.turn_count ?? 0)}
      />
      <KpiCard
        icon="clock"
        tone="green"
        label={t("5 分钟活跃时长")}
        info={t(
          "相邻两次调用间隔不超过 5 分钟才计入。重叠时段只计一次，子代理会话已排除。会话总跨度里的空闲不算。",
        )}
        value={formatHoursMinutes(data?.active_minutes ?? 0)}
      />
      <KpiCard
        icon="bolt"
        tone="purple"
        label={t("累计 AI 执行时长")}
        info={t("各会话裁到当天后的区间长度之和，包含空闲间隔。多段同时进行会相加。")}
        value={formatHoursMinutes(data?.ai_exec_minutes ?? 0)}
      />
      <KpiCard
        icon="daily"
        tone="purple"
        label={t("峰值并行")}
        value={formatTokens(data?.peak_parallel ?? 0)}
      />
      <KpiCard
        icon="source"
        tone="blue"
        label={t("并行强度")}
        value={data?.parallel_intensity != null ? `${formatRatio(data.parallel_intensity)}x` : "—"}
      />
    </div>
  );
}
