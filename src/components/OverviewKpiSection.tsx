import type { ReactNode } from "react";
import { Icon } from "../icons";
import { KpiCard, Spark } from "./Kpi";
import { t } from "../i18n/index";

type Delta = { text: string; tone: "up" | "down" | "flat" } | null;

export function OverviewKpiSection({
  tokenValue,
  tokenDelta,
  sessionValue,
  sessionDelta,
  costValue,
  costDelta,
  costTitle,
  costDetail,
  costActionLabel,
  onCostClick,
  dailyValue,
  dailyDelta,
  cacheHitValue,
  cacheHitHint,
  cacheSavingsDetail,
  spark,
  costSpark,
  live,
}: {
  tokenValue: string;
  tokenDelta: Delta;
  sessionValue: string;
  sessionDelta: Delta;
  costValue: string;
  costDelta: Delta | null;
  costTitle: string | undefined;
  costDetail: ReactNode;
  costActionLabel: string | undefined;
  onCostClick: (() => void) | undefined;
  dailyValue: string;
  dailyDelta: Delta;
  cacheHitValue: string;
  cacheHitHint: string;
  cacheSavingsDetail?: ReactNode;
  spark: number[];
  costSpark: number[];
  live: boolean;
}) {
  return (
    <section className="kpi-row">
      <KpiCard
        icon="tokens"
        tone="purple"
        label={t("总 Token 使用量")}
        value={tokenValue}
        delta={tokenDelta}
        spark={spark}
      />
      <KpiCard
        icon="chat"
        tone="cyan"
        label={t("总会话数")}
        value={sessionValue}
        delta={sessionDelta}
        spark={spark}
      />
      <KpiCard
        icon="cost"
        tone="orange"
        label={t("总费用估算")}
        value={costValue}
        delta={costDelta}
        spark={costSpark}
        title={costTitle}
        detail={costDetail}
        actionLabel={costActionLabel}
        onClick={onCostClick}
      />
      <KpiCard
        icon="daily"
        tone="blue"
        label={t("日均 Token 使用量")}
        value={dailyValue}
        delta={dailyDelta}
        spark={spark}
        live={live}
        radar
      />
      <KpiCard
        icon="tokens"
        tone="cyan"
        label={t("缓存命中率")}
        value={cacheHitValue}
        detail={cacheSavingsDetail}
        hint={cacheHitHint}
        title={cacheHitHint}
      />
    </section>
  );
}

export function OverviewStatusBar({
  costValue,
  costSourceLine,
  unpriced,
  cacheRead,
  cacheCreation,
  reasoning,
  cacheHitRateLabel,
  cacheSavingsLabel,
  rate,
  spark,
  sparkColor,
  updatedAt,
}: {
  costValue: string;
  costSourceLine: string | null;
  unpriced: boolean;
  cacheRead: string;
  cacheCreation: string;
  reasoning: string;
  cacheHitRateLabel: string;
  cacheSavingsLabel?: string | null;
  rate: string;
  spark: number[];
  sparkColor: string;
  updatedAt: string;
}) {
  return (
    <footer className="status-bar">
      <div className="stat-block">
        <span className="muted">{t("费用（估算）")}</span>
        <strong>{costValue}</strong>
        <em>{costSourceLine ?? (unpriced ? t("部分模型单价未配置") : t("已按单价核算"))}</em>
      </div>
      <div className="stat-block">
        <span className="muted">{t("缓存 / 推理")}</span>
        <strong>
          {cacheRead} / {cacheCreation} / {reasoning}
        </strong>
        <em>
          {t("读 / 写 / 推理 · 命中率")} {cacheHitRateLabel}{t("（近似口径）")}{cacheSavingsLabel ? t(" · 省钱 {v0}", { v0: cacheSavingsLabel }) : ""}
        </em>
      </div>
      <div className="stat-block">
        <span className="muted">{t("Token 速率（估算）")}</span>
        <strong>
          {rate} <small>/min</small>
        </strong>
        <Spark values={spark} color={sparkColor} />
      </div>
      <div className="stat-block last">
        <span className="muted">
          <Icon name="clock" size={13} /> {t("数据更新时间")}</span>
        <strong className="clock">{updatedAt}</strong>
      </div>
    </footer>
  );
}
