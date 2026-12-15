import { useState } from "react";
import { SourceGlyph } from "../../components/sourceGlyph";
import { t } from "../../i18n/index";
import type {
  WrappedRhythmBar,
  WrappedRhythmViewModel,
  WrappedViewModel,
} from "../../lib/wrappedCopy";

type HeatmapColorMode = "classic" | "source";

const SOURCE_LEVEL_OPACITY = [0, 0.42, 0.62, 0.82, 1] as const;

export function LabeledBarsSvg({
  bars,
  ariaLabel,
  tall = false,
  showValues = false,
}: {
  bars: WrappedRhythmBar[];
  ariaLabel: string;
  tall?: boolean;
  showValues?: boolean;
}) {
  if (bars.length === 0) {
    return null;
  }
  const width = 440;
  const height = tall ? 168 : 112;
  const topPad = showValues ? 18 : 6;
  const bottomPad = 20;
  const plotHeight = height - topPad - bottomPad;
  const max = Math.max(...bars.map((bar) => bar.tokens), 1);
  const gap = bars.length > 20 ? 2 : bars.length > 10 ? 5 : 10;
  const barWidth = Math.max(2, (width - gap * Math.max(bars.length - 1, 0)) / bars.length);
  const labelStride = bars.length > 20 ? 5 : 1;

  return (
    <svg
      className={tall ? "wc-bars-svg wc-bars-svg--tall" : "wc-bars-svg"}
      viewBox={`0 0 ${width} ${height}`}
      role="img"
      aria-label={ariaLabel}
    >
      {bars.map((bar, index) => {
        const isZero = bar.tokens <= 0;
        const isPeak = !isZero && bar.tokens === max;
        const barHeight = isZero
          ? 4
          : Math.max(8, Math.round((bar.tokens / max) * plotHeight));
        const x = index * (barWidth + gap);
        const y = topPad + (plotHeight - barHeight);
        const cx = x + barWidth / 2;
        const cls = isZero
          ? "wc-bar-rect is-zero"
          : isPeak
            ? "wc-bar-rect is-peak"
            : "wc-bar-rect";
        const showLabel = index % labelStride === 0 || index === bars.length - 1;
        return (
          <g key={bar.key}>
            <rect
              className={cls}
              x={x}
              y={y}
              width={barWidth}
              height={barHeight}
              rx={Math.min(4, barWidth / 2)}
            />
            {showValues && !isZero ? (
              <text className="wc-bar-val" x={cx} y={Math.max(10, y - 4)} textAnchor="middle">
                {bar.tokensLabel}
              </text>
            ) : null}
            {showLabel ? (
              <text className="wc-bar-label" x={cx} y={height - 4} textAnchor="middle">
                {bar.label}
              </text>
            ) : null}
          </g>
        );
      })}
    </svg>
  );
}

export function RhythmHeatmapPanel({ rhythm }: { rhythm: WrappedRhythmViewModel }) {
  const [colorMode, setColorMode] = useState<HeatmapColorMode>("classic");
  const cols = rhythm.heatmapColumns;
  const cell = 6.5;
  const gap = 1.6;
  const step = cell + gap;
  const topPad = 14;
  const svgWidth = Math.max(cols.length * step - gap, 100);
  const svgHeight = topPad + 7 * step - gap;

  return (
    <section className="wc-panel">
      <div className="wc-panel-head">
        <h2 className="wc-panel-title">{t("构建热力图")}</h2>
        <div
          className="wc-mode-toggle"
          role="radiogroup"
          aria-label={t("热力图着色模式")}
        >
          <button
            type="button"
            role="radio"
            aria-checked={colorMode === "classic"}
            className={colorMode === "classic" ? "wc-mode-btn is-active" : "wc-mode-btn"}
            onClick={() => setColorMode("classic")}
          >
            {t("经典色阶")}
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={colorMode === "source"}
            className={colorMode === "source" ? "wc-mode-btn is-active" : "wc-mode-btn"}
            onClick={() => setColorMode("source")}
          >
            {t("按主力来源")}
          </button>
        </div>
      </div>

      <svg
        className="wc-heatmap-svg"
        viewBox={`0 0 ${svgWidth} ${svgHeight}`}
        role="img"
        aria-label={t("构建热力图")}
        data-heatmap-mode={colorMode}
      >
        {rhythm.heatmapMonthLabels.map((mark) => (
          <text
            key={`${mark.colIndex}-${mark.label}`}
            className="wc-heat-month"
            x={mark.colIndex * step}
            y={9}
          >
            {mark.label}
          </text>
        ))}
        {cols.map((column, colIndex) =>
          column.map((item, rowIndex) => {
            if (!item.inRange) {
              return null;
            }
            const x = colIndex * step;
            const y = topPad + rowIndex * step;
            if (colorMode === "source" && item.tokens > 0 && item.topSourceColor) {
              const opacity =
                SOURCE_LEVEL_OPACITY[Math.min(Math.max(item.level, 1), 4)] ?? 1;
              return (
                <rect
                  key={item.key}
                  className="wc-heat-cell"
                  x={x}
                  y={y}
                  width={cell}
                  height={cell}
                  rx={1.5}
                  fill={item.topSourceColor}
                  fillOpacity={opacity}
                />
              );
            }
            const levelClass = `wc-heat-cell is-l${Math.min(Math.max(item.level, 0), 4)}`;
            return (
              <rect
                key={item.key}
                className={levelClass}
                x={x}
                y={y}
                width={cell}
                height={cell}
                rx={1.5}
              />
            );
          }),
        )}
      </svg>

      {colorMode === "classic" ? (
        <div className="wc-heat-legend">
          <span>{t("少")}</span>
          {[0, 1, 2, 3, 4].map((level) => (
            <span key={level} className={`wc-heat-swatch is-l${level}`} aria-hidden="true" />
          ))}
          <span>{t("多")}</span>
        </div>
      ) : (
        <ul className="wc-share-legend">
          {rhythm.heatmapSources.map((source) => (
            <li key={source.slug}>
              <span className="wc-dot" style={{ background: source.color }} />
              <span>{source.label}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

export function RhythmCalendarPanel({ rhythm }: { rhythm: WrappedRhythmViewModel }) {
  return (
    <section className="wc-panel">
      <h2 className="wc-panel-title">{t("日历矩阵")}</h2>
      <div className="wc-cal-weekdays">
        {rhythm.weekdayShortLabels.map((label) => (
          <span key={label} className="wc-cal-wd">
            {label}
          </span>
        ))}
      </div>
      <div className="wc-cal-grid">
        {rhythm.calendarWeeks.flat().map((cell) =>
          cell.inRange ? (
            <div
              key={cell.key}
              className={`wc-cal-cell is-l${Math.min(Math.max(cell.level, 0), 4)}`}
            >
              <span>{cell.dayNum}</span>
              {cell.tokens > 0 && cell.topSourceColor ? (
                <span
                  className="wc-cal-dot"
                  style={{ background: cell.topSourceColor }}
                  aria-hidden="true"
                />
              ) : null}
            </div>
          ) : (
            <div key={cell.key} className="wc-cal-cell is-pad" aria-hidden="true" />
          ),
        )}
      </div>
    </section>
  );
}

export function RhythmDaySourcesPanel({ rhythm }: { rhythm: WrappedRhythmViewModel }) {
  return (
    <section className="wc-panel">
      <h2 className="wc-panel-title">{t("每日主力来源")}</h2>
      <div className="wc-day-sources">
        {rhythm.bars.slice(0, 14).map((bar) => (
          <div key={bar.key} className="wc-day-source-row">
            <span className="wc-day-source-day">{bar.label}</span>
            {bar.topSourceSlug && bar.topSourceLabel ? (
              <span className="wc-day-source-name">
                <span
                  className="wc-source-glyph"
                  style={{ color: bar.topSourceColor ?? undefined }}
                >
                  <SourceGlyph source={bar.topSourceSlug} size={13} />
                </span>
                <span>{bar.topSourceLabel}</span>
              </span>
            ) : (
              <span className="wc-day-source-day">—</span>
            )}
          </div>
        ))}
      </div>
    </section>
  );
}

export function RhythmVisualPanels({ rhythm }: { rhythm: WrappedRhythmViewModel }) {
  const isHeatmap = rhythm.layout === "year" || rhythm.layout === "custom_heatmap";
  const isCalendar = rhythm.layout === "month" || rhythm.layout === "custom_calendar";

  if (isHeatmap) {
    return (
      <>
        <RhythmHeatmapPanel rhythm={rhythm} />
        <section className="wc-panel">
          <h2 className="wc-panel-title">{rhythm.barsTitle}</h2>
          <LabeledBarsSvg bars={rhythm.bars} ariaLabel={rhythm.barsTitle} />
        </section>
      </>
    );
  }
  if (isCalendar) {
    return (
      <>
        <RhythmCalendarPanel rhythm={rhythm} />
        <section className="wc-panel">
          <h2 className="wc-panel-title">{rhythm.barsTitle}</h2>
          <LabeledBarsSvg bars={rhythm.bars} ariaLabel={rhythm.barsTitle} />
        </section>
      </>
    );
  }
  return (
    <>
      <section className="wc-panel">
        <h2 className="wc-panel-title">{rhythm.barsTitle}</h2>
        <LabeledBarsSvg
          bars={rhythm.bars}
          ariaLabel={rhythm.barsTitle}
          tall
          showValues={rhythm.bars.length <= 10}
        />
      </section>
      <RhythmDaySourcesPanel rhythm={rhythm} />
    </>
  );
}

export function RhythmCardBody({ data }: { data: WrappedViewModel }) {
  const { rhythm } = data;
  if (!rhythm) {
    return null;
  }

  return (
    <div className="wc-body" data-rhythm-layout={rhythm.layout}>
      <div className="wc-card-head-block">
        <h1 className="wc-card-title">{rhythm.title}</h1>
        <p className="wc-subtitle">{rhythm.subtitle}</p>
      </div>

      <div className="wc-kpi-grid wc-kpi-grid--3">
        {rhythm.kpis.map((kpi, index) => (
          <div key={kpi.label} className="wc-kpi wc-kpi--compact">
            <span className="wc-kpi-label">{kpi.label}</span>
            <span className="wc-kpi-value">{kpi.value}</span>
            {index === 1 && rhythm.streakNote ? (
              <span className="wc-cursor-note">{rhythm.streakNote}</span>
            ) : null}
          </div>
        ))}
      </div>

      <RhythmVisualPanels rhythm={rhythm} />
    </div>
  );
}

export function CircadianRadialSvg({
  circadian,
  compact = false,
}: {
  circadian: NonNullable<WrappedViewModel["circadian"]>;
  compact?: boolean;
}) {
  const cx = 140;
  const cy = 140;
  const innerR = 48;
  const maxLen = 58;

  return (
    <svg
      className={compact ? "wc-circ-svg wc-circ-svg--compact" : "wc-circ-svg"}
      viewBox="0 0 280 280"
      role="img"
      aria-label={t("24 小时径向生物钟图")}
    >
      <circle className="wc-circ-ring" cx={cx} cy={cy} r={innerR} />
      <circle className="wc-circ-ring" cx={cx} cy={cy} r={innerR + maxLen * 0.5} />
      <circle className="wc-circ-ring" cx={cx} cy={cy} r={innerR + maxLen} />

      {circadian.hourly.map((slot) => {
        const angle = ((slot.hour / 24) * 360 - 90) * (Math.PI / 180);
        const cos = Math.cos(angle);
        const sin = Math.sin(angle);
        const len = slot.tokens > 0 ? Math.max(10, Math.round(slot.ratio * maxLen)) : 5;
        const x1 = cx + cos * innerR;
        const y1 = cy + sin * innerR;
        const x2 = cx + cos * (innerR + len);
        const y2 = cy + sin * (innerR + len);
        const cls = slot.isPeak
          ? "wc-circ-bar is-peak"
          : slot.isQuiet
            ? "wc-circ-bar is-quiet"
            : slot.tokens <= 0
              ? "wc-circ-bar is-zero"
              : "wc-circ-bar is-active";
        return (
          <line
            key={slot.hour}
            className={cls}
            x1={x1.toFixed(1)}
            y1={y1.toFixed(1)}
            x2={x2.toFixed(1)}
            y2={y2.toFixed(1)}
            strokeWidth={slot.isPeak ? 7 : 5.5}
          />
        );
      })}

      <text className="wc-circ-axis" x={cx} y={18} textAnchor="middle">
        00
      </text>
      <text className="wc-circ-axis" x={264} y={cy + 4} textAnchor="middle">
        06
      </text>
      <text className="wc-circ-axis" x={cx} y={270} textAnchor="middle">
        12
      </text>
      <text className="wc-circ-axis" x={16} y={cy + 4} textAnchor="middle">
        18
      </text>

      <text className="wc-circ-center-main" x={cx} y={cy - 2} textAnchor="middle">
        {circadian.peakWindowLabel}
      </text>
      <text className="wc-circ-center-sub" x={cx} y={cy + 16} textAnchor="middle">
        {circadian.peakShareLabel}
      </text>
    </svg>
  );
}

export function CircadianCardBody({ data }: { data: WrappedViewModel }) {
  const { circadian } = data;
  if (!circadian) {
    return null;
  }

  return (
    <div className="wc-body" data-chronotype={circadian.chronotypeId}>
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("24 小时生物钟")}</span>
        </div>
        <h1 className="wc-card-title">{circadian.chronotypeTitle}</h1>
        <p className="wc-subtitle">{circadian.chronotypeDescription}</p>
      </div>

      <section className="wc-panel">
        <div className="wc-circ-stage">
          <CircadianRadialSvg circadian={circadian} />
        </div>
      </section>

      <div className="wc-kpi-grid">
        <div className="wc-kpi">
          <span className="wc-kpi-label">{t("峰值 4 小时")}</span>
          <span className="wc-kpi-value">{circadian.peakWindowLabel}</span>
          <span className="wc-cursor-note">{circadian.peakShareLabel}</span>
        </div>
        <div className="wc-kpi">
          <span className="wc-kpi-label">{t("最安静 3 小时")}</span>
          <span className="wc-kpi-value">{circadian.quietWindowLabel}</span>
        </div>
      </div>

      <CircadianWeekdayComparePanel circadian={circadian} />
    </div>
  );
}

export function LateNightCardBody({ data }: { data: WrappedViewModel }) {
  const { lateNight } = data;
  if (!lateNight) {
    return null;
  }

  return (
    <div className="wc-body" data-late-night-kind={lateNight.kind}>
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("深夜最晚时刻")}</span>
          <span className="wc-pill wc-pill--subtle">{lateNight.kindBadge}</span>
        </div>
      </div>

      <section className="wc-clock-hero">
        <p className="wc-clock-digits">{lateNight.latestTime}</p>
        <p className="wc-clock-cutoff">{lateNight.cutoffAnnotation}</p>
        <p className="wc-clock-desc">{lateNight.kindDescription}</p>
      </section>

      <div className="wc-kpi-grid wc-kpi-grid--3">
        {lateNight.kpis.map((kpi) => (
          <div key={kpi.label} className="wc-kpi wc-kpi--compact">
            <span className="wc-kpi-label">{kpi.label}</span>
            <span className="wc-kpi-value">{kpi.value}</span>
          </div>
        ))}
      </div>

      <LateNightAttributionPanel lateNight={lateNight} />

      <p className="wc-late-note">
        {t("口径说明：仅本卡按 05:00 切分，不改动核心每日汇总与经典 00:00–06:00 深夜占比。")}
      </p>
    </div>
  );
}

export function CircadianWeekdayComparePanel({
  circadian,
}: {
  circadian: NonNullable<WrappedViewModel["circadian"]>;
}) {
  return (
    <section className="wc-panel">
      <h2 className="wc-panel-title">{t("工作日 vs 周末日均")}</h2>
      <div className="wc-compare-rows">
        <div className="wc-compare-row">
          <div className="wc-compare-meta">
            <span>{t("工作日日均")}</span>
            <span className="wc-compare-val">{circadian.weekdayAvgLabel}</span>
          </div>
          <div className="wc-project-track">
            <div className="wc-project-fill" style={{ width: `${circadian.weekdayRatioPct}%` }} />
          </div>
        </div>
        <div className="wc-compare-row">
          <div className="wc-compare-meta">
            <span>{t("周末日均")}</span>
            <span className="wc-compare-val">{circadian.weekendAvgLabel}</span>
          </div>
          <div className="wc-project-track">
            <div className="wc-project-fill" style={{ width: `${circadian.weekendRatioPct}%` }} />
          </div>
        </div>
      </div>
      <p className="wc-compare-note">{circadian.weekdaySummaryNote}</p>
    </section>
  );
}

export function LateNightAttributionPanel({
  lateNight,
}: {
  lateNight: NonNullable<WrappedViewModel["lateNight"]>;
}) {
  return (
    <section className="wc-panel">
      <h2 className="wc-panel-title">
        {lateNight.projectLabel ? t("关联来源与项目") : t("关联来源")}
      </h2>
      <div className="wc-late-attr">
        <span className="wc-source-badge">
          <span className="wc-source-glyph" style={{ color: lateNight.sourceColor }}>
            <SourceGlyph source={lateNight.sourceSlug} size={14} />
          </span>
          <span>{lateNight.sourceLabel}</span>
        </span>
        {lateNight.projectLabel ? <span className="wc-tag">{lateNight.projectLabel}</span> : null}
      </div>
    </section>
  );
}
