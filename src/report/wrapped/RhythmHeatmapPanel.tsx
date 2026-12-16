import { useState } from "react";
import { t } from "../../i18n/index";
import { SOURCE_LEVEL_OPACITY } from "../../lib/wrappedHeatmap";
import type { WrappedRhythmViewModel } from "../../lib/wrappedCopy";

export function RhythmHeatmapPanel({ rhythm }: { rhythm: WrappedRhythmViewModel }) {
  const [localMode, setLocalMode] = useState(false);
  const colorMode = (rhythm.sourceMode ?? localMode) ? "source" : "classic";
  const locked = rhythm.sourceMode !== undefined && !rhythm.onSourceModeChange;
  const changeMode = rhythm.onSourceModeChange ?? setLocalMode;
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
        {!locked ? (
          <div className="wc-mode-toggle" role="radiogroup" aria-label={t("热力图着色模式")}>
            <button
              type="button"
              role="radio"
              aria-checked={colorMode === "classic"}
              className={colorMode === "classic" ? "wc-mode-btn is-active" : "wc-mode-btn"}
              onClick={() => changeMode(false)}
            >
              {t("经典色阶")}
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={colorMode === "source"}
              className={colorMode === "source" ? "wc-mode-btn is-active" : "wc-mode-btn"}
              onClick={() => changeMode(true)}
            >
              {t("按主力来源")}
            </button>
          </div>
        ) : null}
      </div>

      <svg
        className="wc-heatmap-svg"
        viewBox={`0 0 ${svgWidth} ${svgHeight}`}
        role={rhythm.openDay ? "group" : "img"}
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
            const source = colorMode === "source" && item.tokens > 0 && item.topSourceColor;
            const level = Math.min(Math.max(item.level, 0), 4);
            const date = item.date;
            const openDay = rhythm.openDay;
            const interactive = date && openDay && item.tokens > 0;
            return (
              <rect
                key={item.key}
                className={source ? "wc-heat-cell" : "wc-heat-cell is-l" + level}
                x={x}
                y={y}
                width={cell}
                height={cell}
                rx={1.5}
                fill={source || undefined}
                fillOpacity={source ? SOURCE_LEVEL_OPACITY[level] : undefined}
                role={interactive ? "button" : undefined}
                tabIndex={interactive ? 0 : undefined}
                aria-label={interactive ? t("打开 {date} 工作时间线", { date }) : undefined}
                onClick={interactive ? () => openDay(date) : undefined}
                onKeyDown={
                  interactive
                    ? (event) => {
                        if (event.key !== "Enter" && event.key !== " ") return;
                        event.preventDefault();
                        openDay(date);
                      }
                    : undefined
                }
              >
                <title>
                  {date} · {item.tokens} Token
                </title>
              </rect>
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
      {rhythm.cursorHeatmapOverlay ? (
        <p className="wc-cursor-note">
          {t("热力图已叠加 Cursor 账号活跃，不计入上方本机总 Token 与活跃天数")}
        </p>
      ) : null}
    </section>
  );
}
