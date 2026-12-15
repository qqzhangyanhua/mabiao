import { shouldShowBarLabel, type PosterDayBar } from "./posterTypes";
import { t } from "../i18n/index";

const CHART_HEIGHT = 140;
const DENSE_CHART_WIDTH = 620;

export function DailyBarChart({
  days,
  ariaLabel,
}: {
  days: PosterDayBar[];
  ariaLabel?: string;
}) {
  const count = days.length;
  const veryDense = count > 14;
  const medium = count > 10 && !veryDense;
  const gap = veryDense ? (count > 35 ? 2 : 5) : medium ? 16 : 40;
  const barWidth = veryDense
    ? Math.max(4, (DENSE_CHART_WIDTH - gap * Math.max(count - 1, 0)) / Math.max(count, 1))
    : medium
      ? 34
      : 48;
  const fontSize = veryDense ? 11 : medium ? 13 : 14;
  const max = Math.max(...days.map((day) => day.tokens), 1);
  const width = Math.max(1, count * (barWidth + gap) - gap);
  return (
    <svg
      className="rp-bars"
      viewBox={`0 0 ${width} ${CHART_HEIGHT + 28}`}
      role="img"
      aria-label={ariaLabel ?? t("按天消耗")}
    >
      {days.map((day, index) => {
        const height = (day.tokens / max) * CHART_HEIGHT;
        const x = index * (barWidth + gap);
        const showLabel = shouldShowBarLabel(index, count, 10);
        return (
          <g key={`${t(day.label)}-${index}`}>
            <rect
              x={x}
              y={CHART_HEIGHT - height}
              width={barWidth}
              height={height}
              rx={veryDense ? 2 : medium ? 5 : 8}
              fill="var(--rp-accent)"
            />
            {showLabel ? (
              <text
                x={x + barWidth / 2}
                y={CHART_HEIGHT + 22}
                textAnchor="middle"
                fill="var(--rp-muted)"
                fontSize={fontSize}
                fontWeight="650"
              >
                {t(day.label)}
              </text>
            ) : null}
          </g>
        );
      })}
    </svg>
  );
}
