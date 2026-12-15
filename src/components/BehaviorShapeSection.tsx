import { t } from "../i18n/index";
import { formatHoursMinutes, formatTokens } from "../lib/format";
import type { BehaviorHistogramDto } from "../types";

type MedianFormatter = (value: number) => string;

function formatMessageMedian(value: number): string {
  return t("{v0} 条", { v0: value % 1 === 0 ? String(value) : value.toFixed(1) });
}

function formatDurationMedian(value: number): string {
  if (value < 1) {
    return t("约 {v0} 秒", { v0: Math.max(1, Math.round(value * 60)) });
  }
  return formatHoursMinutes(value);
}

function formatAutonomyMedian(value: number): string {
  return t("{v0} 次/问", { v0: value.toFixed(1) });
}

function HistogramCard({
  title,
  subtitle,
  histogram,
  formatMedian,
  emptyText,
}: {
  title: string;
  subtitle: string;
  histogram: BehaviorHistogramDto;
  formatMedian: MedianFormatter;
  emptyText: string;
}) {
  const maxCount = Math.max(0, ...histogram.bins.map((bin) => bin.count));
  const modeBin = histogram.bins.find((bin) => bin.is_mode);

  return (
    <article className="portrait-hist-card">
      <div className="portrait-hist-head">
        <div>
          <h3>{title}</h3>
          <p className="portrait-note">{subtitle}</p>
        </div>
        <div className="portrait-hist-meta">
          <span className="portrait-hist-pill">
            {t("样本 {v0}", { v0: formatTokens(histogram.sample_count) })}
          </span>
          <span className="portrait-hist-pill">
            {t("中位 {v0}", {
              v0: histogram.median == null ? "—" : formatMedian(histogram.median),
            })}
          </span>
          {modeBin && (
            <span className="portrait-hist-pill is-mode">
              {t("众数峰 {v0}", { v0: modeBin.label })}
            </span>
          )}
        </div>
      </div>

      {histogram.sample_count === 0 ? (
        <p className="portrait-empty">{emptyText}</p>
      ) : (
        <div className="portrait-hist-bars" role="list" aria-label={title}>
          {histogram.bins.map((bin) => {
            const heightPct =
              maxCount > 0 && bin.count > 0 ? Math.max(10, Math.round((bin.count / maxCount) * 100)) : 0;
            const binTitle = bin.is_mode
              ? `${bin.label}: ${formatTokens(bin.count)} (${t("众数峰")})`
              : `${bin.label}: ${formatTokens(bin.count)}`;
            return (
              <div
                key={bin.key}
                role="listitem"
                className={`portrait-hist-col${bin.is_mode ? " is-mode" : ""}`}
                data-mode={bin.is_mode ? "true" : "false"}
                title={binTitle}
              >
                <span className="portrait-hist-count">{formatTokens(bin.count)}</span>
                <div className="portrait-hist-track">
                  <div
                    className="portrait-hist-bar"
                    style={{ height: `${heightPct}%` }}
                  />
                </div>
                <span className="portrait-hist-label">{bin.label}</span>
              </div>
            );
          })}
        </div>
      )}
    </article>
  );
}

export function BehaviorShapeSection({
  messageHistogram,
  activeDurationHistogram,
  autonomyHistogram,
}: {
  messageHistogram: BehaviorHistogramDto;
  activeDurationHistogram: BehaviorHistogramDto;
  autonomyHistogram: BehaviorHistogramDto;
}) {
  return (
    <section className="panel">
      <div className="panel-head">
        <div>
          <h2>{t("会话形态直方图")}</h2>
          <p className="panel-note">
            {t("3 组 6 桶分布并高亮众数峰；自主度按「每条人类提问的工具调用次数」计算，已剔除非人类自动化提示。")}
          </p>
        </div>
      </div>
      <div className="portrait-hist-grid">
        <HistogramCard
          title={t("消息数分布")}
          subtitle={t("基于已索引会话的有效消息条数")}
          histogram={messageHistogram}
          formatMedian={formatMessageMedian}
          emptyText={t("当前筛选下暂无已索引会话消息分布。")}
        />
        <HistogramCard
          title={t("5 分钟活跃时长分布")}
          subtitle={t("单场会话的 5 分钟活跃时长分桶")}
          histogram={activeDurationHistogram}
          formatMedian={formatDurationMedian}
          emptyText={t("当前筛选下暂无会话活跃时长样本。")}
        />
        <HistogramCard
          title={t("自主度（工具 / 人类提问）")}
          subtitle={t("每条人类提问触发的工具调用次数")}
          histogram={autonomyHistogram}
          formatMedian={formatAutonomyMedian}
          emptyText={t("当前筛选下暂无已索引的人类提问与工具样本。")}
        />
      </div>
    </section>
  );
}
