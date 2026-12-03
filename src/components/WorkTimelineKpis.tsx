import {
  formatCompact,
  formatHoursMinutes,
  formatRatio,
  formatTokens,
  formatUsd,
} from "../lib/format";
import { timelineDayCost } from "../lib/workTimelineWeek";
import type { WorkTimelineDto } from "../types";
import { KpiCard } from "./Kpi";
import { t } from "../i18n/index";

export function WorkTimelineKpis({ data }: { data: WorkTimelineDto | null }) {
  const cost = timelineDayCost(data?.segments ?? []);
  return (
    <div className="kpi-row worktime-kpis">
      <KpiCard
        icon="tokens"
        tone="purple"
        label={t("当日 Token 总消耗")}
        value={formatCompact(data?.total_tokens ?? 0)}
      />
      <KpiCard
        icon="cost"
        tone="orange"
        label={t("当日费用")}
        value={formatUsd(cost, cost == null)}
      />
      <KpiCard
        icon="sessions"
        tone="cyan"
        label={t("工作片段数")}
        value={formatTokens(data?.segment_count ?? 0)}
      />
      <KpiCard icon="chat" tone="orange" label={t("对话轮次")} value={formatTokens(data?.turn_count ?? 0)} />
      <KpiCard
        icon="clock"
        tone="blue"
        label={t("累计 AI 执行时长")}
        value={formatHoursMinutes(data?.ai_exec_minutes ?? 0)}
      />
      <KpiCard icon="daily" tone="purple" label={t("峰值并行")} value={formatTokens(data?.peak_parallel ?? 0)} />
      <KpiCard
        icon="trend"
        tone="cyan"
        label={t("并行强度")}
        value={data?.parallel_intensity != null ? `${formatRatio(data.parallel_intensity)}x` : "—"}
      />
    </div>
  );
}
