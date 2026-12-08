import { useId, type ReactNode } from "react";
import { Icon, type IconName } from "../icons";
import { t } from "../i18n/index";

export type KpiTone = "purple" | "cyan" | "orange" | "blue" | "green";

export function toneColor(tone: KpiTone): string {
  if (tone === "cyan") return "var(--cyan-fg)";
  if (tone === "orange") return "var(--orange-fg)";
  if (tone === "blue") return "var(--blue-fg)";
  if (tone === "green") return "var(--green-fg)";
  return "var(--purple-fg)";
}

export function KpiCard({
  icon,
  tone,
  label,
  value,
  delta,
  spark,
  live,
  radar,
  hint,
  detail,
  title,
  info,
  actionLabel,
  onClick,
}: {
  icon: IconName;
  tone: KpiTone;
  label: string;
  value: string;
  delta?: { text: string; tone: "up" | "down" | "flat" } | null;
  spark?: number[];
  live?: boolean;
  radar?: boolean;
  hint?: string;
  detail?: ReactNode;
  title?: string;
  info?: string;
  actionLabel?: string;
  onClick?: () => void;
}) {
  const interactive = onClick != null;
  const cardTitle = title ?? hint;
  const hasSpark = Boolean(spark && spark.length >= 2);
  const cardClassName = `kpi tone-${tone}${hasSpark ? " has-spark" : ""}${interactive ? " is-clickable" : ""}`;
  const body = (
    <>
      {radar ? <div className="radar" /> : null}
      <div className="kpi-top">
        <span className="kpi-ico">
          <Icon name={icon} size={14} />
        </span>
        <span className="kpi-label">{label}</span>
        {info ? <span className="kpi-info" title={info} aria-label={info} /> : null}
        {live ? (
          <span className="live-tag">
            <i /> {t("实时")}</span>
        ) : null}
      </div>
      <div className="kpi-value">{value}</div>
      {detail ? <div className="kpi-detail">{detail}</div> : null}
      {hint ? <p className="kpi-hint">{hint}</p> : null}
      {actionLabel ? (
        <div className="kpi-foot">
          <span className="kpi-action">
            {actionLabel}
            <Icon name="chevron" size={12} className="flip" />
          </span>
        </div>
      ) : delta ? (
        <div className="kpi-foot">
          <span className={`delta ${delta.tone}`}>{delta.text}</span>
        </div>
      ) : null}
      {spark ? <Spark values={spark} color={toneColor(tone)} /> : null}
    </>
  );
  if (interactive) {
    return (
      <button
        type="button"
        className={cardClassName}
        aria-label={[label, value, hint, actionLabel, title].filter(Boolean).join(t("，"))}
        title={cardTitle}
        onClick={onClick}
      >
        {body}
      </button>
    );
  }
  return (
    <article className={cardClassName} title={cardTitle}>
      {body}
    </article>
  );
}

export function Spark({ values, color }: { values: number[]; color: string }) {
  const gradId = useId();
  if (values.length < 2) {
    return <svg className="spark" viewBox="0 0 120 36" aria-hidden="true" />;
  }
  const max = Math.max(...values);
  const min = Math.min(...values);
  const w = 120;
  const h = 36;
  const pts = values.map((v, i) => {
    const x = (i / (values.length - 1)) * w;
    const y =
      max === min
        ? max > 0
          ? h * 0.55
          : h - 4
        : h - ((v - min) / (max - min)) * (h - 8) - 4;
    return { x, y };
  });
  let linePath = `M ${pts[0].x.toFixed(1)},${pts[0].y.toFixed(1)}`;
  for (let i = 1; i < pts.length; i += 1) {
    const prev = pts[i - 1];
    const curr = pts[i];
    const mx = ((prev.x + curr.x) / 2).toFixed(1);
    linePath += ` C ${mx},${prev.y.toFixed(1)} ${mx},${curr.y.toFixed(1)} ${curr.x.toFixed(1)},${curr.y.toFixed(1)}`;
  }
  const areaPath = `${linePath} L ${w},${h} L 0,${h} Z`;
  return (
    <svg
      className="spark"
      viewBox={`0 0 ${w} ${h}`}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={color} stopOpacity="0.28" />
          <stop offset="100%" stopColor={color} stopOpacity="0.01" />
        </linearGradient>
      </defs>
      <path d={areaPath} fill={`url(#${gradId})`} />
      <path
        d={linePath}
        fill="none"
        stroke={color}
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function LegendRow({
  color,
  label,
  value,
  extra,
  icon,
  onClick,
}: {
  color: string;
  label: string;
  value: string;
  extra?: string;
  icon?: ReactNode;
  onClick?: () => void;
}) {
  const className = icon ? "legend-row has-icon" : "legend-row";
  const content = (
    <>
      <i style={{ background: color }} />
      {icon}
      <span className="legend-label">{label}</span>
      <span className="legend-nums">
        <strong>{value}</strong>
        {extra ? <em>{extra}</em> : null}
      </span>
    </>
  );
  if (onClick) {
    return (
      <button type="button" className={`${className} is-clickable`} onClick={onClick}>
        {content}
      </button>
    );
  }
  return <div className={className}>{content}</div>;
}
