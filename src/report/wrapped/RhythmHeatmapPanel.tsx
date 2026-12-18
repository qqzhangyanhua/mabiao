import { useMemo, useState } from "react";
import { t } from "../../i18n/index";
import { formatCompact } from "../../lib/format";
import { quantileLevel, SOURCE_LEVEL_OPACITY } from "../../lib/wrappedHeatmap";
import type { WrappedHeatmapCell, WrappedRhythmViewModel } from "../../lib/wrappedCopy";

function cellTokensForSource(cell: WrappedHeatmapCell, slug: string): number {
  const matched = cell.sources.find((item) => item.slug === slug);
  if (matched) {
    return matched.tokens;
  }
  return cell.topSourceSlug === slug ? cell.tokens : 0;
}

function cellTooltip(
  cell: WrappedHeatmapCell,
  activeSource: { slug: string; label: string } | null,
  filteredTokens: number,
): string {
  const date = cell.date ?? "";
  if (activeSource && filteredTokens > 0) {
    return `${date} · ${activeSource.label} ${formatCompact(filteredTokens)} Token`;
  }
  if (cell.tokens <= 0) {
    return `${date} · 0 Token`;
  }
  if (cell.sources.length > 0) {
    const breakdown = cell.sources.map((s) => `${s.label} ${s.tokensLabel}`).join(" · ");
    return `${date} · ${formatCompact(cell.tokens)} Token (${breakdown})`;
  }
  return `${date} · ${formatCompact(cell.tokens)} Token`;
}

export function RhythmHeatmapPanel({ rhythm }: { rhythm: WrappedRhythmViewModel }) {
  const [localMode, setLocalMode] = useState(false);
  const [selectedSource, setSelectedSource] = useState<string | null>(null);
  const colorMode = (rhythm.sourceMode ?? localMode) ? "source" : "classic";
  const locked = rhythm.sourceMode !== undefined && !rhythm.onSourceModeChange;
  const changeMode = rhythm.onSourceModeChange ?? setLocalMode;
  const cols = rhythm.heatmapColumns;
  const activeSource = useMemo(() => {
    if (colorMode !== "source" || !selectedSource) {
      return null;
    }
    return rhythm.heatmapSources.find((item) => item.slug === selectedSource) ?? null;
  }, [colorMode, rhythm.heatmapSources, selectedSource]);

  const activeSourcePositive = useMemo(() => {
    if (!activeSource) {
      return [];
    }
    const values: number[] = [];
    for (const column of cols) {
      for (const item of column) {
        if (!item.inRange) {
          continue;
        }
        const tokens = cellTokensForSource(item, activeSource.slug);
        if (tokens > 0) {
          values.push(tokens);
        }
      }
    }
    values.sort((a, b) => a - b);
    return values;
  }, [activeSource, cols]);

  const legendSources = useMemo(() => {
    if (!locked) {
      return rhythm.heatmapSources;
    }
    if (activeSource) {
      return [activeSource];
    }
    const painted = rhythm.heatmapSources.filter((item) => item.hasTopDay);
    return painted.length > 0 ? painted : rhythm.heatmapSources;
  }, [activeSource, locked, rhythm.heatmapSources]);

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
              onClick={() => {
                setSelectedSource(null);
                changeMode(false);
              }}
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
        style={{ aspectRatio: `${svgWidth} / ${svgHeight}` }}
        role={rhythm.openDay ? "group" : "img"}
        aria-label={t("构建热力图")}
        data-heatmap-mode={colorMode}
        data-heatmap-source={activeSource?.slug ?? undefined}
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
            const filteredTokens = activeSource ? cellTokensForSource(item, activeSource.slug) : 0;
            const level = activeSource
              ? quantileLevel(filteredTokens, activeSourcePositive)
              : Math.min(Math.max(item.level, 0), 4);
            const source = activeSource
              ? filteredTokens > 0
                ? activeSource.color
                : false
              : colorMode === "source" && item.tokens > 0 && item.topSourceColor;
            const date = item.date;
            const openDay = rhythm.openDay;
            const interactive = date && openDay && (activeSource ? filteredTokens > 0 : item.tokens > 0);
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
                <title>{cellTooltip(item, activeSource, filteredTokens)}</title>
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
          {legendSources.map((source) => {
            const isSelected = activeSource?.slug === source.slug;
            const isDimmed = activeSource != null && !isSelected;
            return (
              <li key={source.slug}>
                {!locked ? (
                  <button
                    type="button"
                    aria-pressed={isSelected}
                    className={
                      isSelected
                        ? "wc-heat-source-btn is-selected"
                        : isDimmed
                          ? "wc-heat-source-btn is-dimmed"
                          : "wc-heat-source-btn"
                    }
                    onClick={() =>
                      setSelectedSource((prev) => (prev === source.slug ? null : source.slug))
                    }
                  >
                    <span className="wc-dot" style={{ background: source.color }} />
                    <span>{source.label}</span>
                  </button>
                ) : (
                  <>
                    <span className="wc-dot" style={{ background: source.color }} />
                    <span>{source.label}</span>
                  </>
                )}
              </li>
            );
          })}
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
