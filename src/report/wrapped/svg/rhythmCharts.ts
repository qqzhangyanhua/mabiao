import { t } from "../../../i18n/runtime";
import { SOURCE_LEVEL_OPACITY } from "../../../lib/wrappedHeatmap";
import type { WrappedRhythmBar, WrappedRhythmViewModel } from "../../../lib/wrappedCopy";
import type { WrappedSvgPalette } from "./palette";
import { escapeXml, estimateTextWidth, svgText, truncateText } from "./primitives";

export function renderLabeledBarsSvg(opts: {
  x: number;
  y: number;
  width: number;
  height: number;
  bars: WrappedRhythmBar[];
  palette: WrappedSvgPalette;
  showValues?: boolean;
}): string {
  if (opts.bars.length === 0) {
    return "";
  }
  const topPad = opts.showValues ? 16 : 6;
  const bottomPad = 18;
  const plotH = Math.max(20, opts.height - topPad - bottomPad);
  const max = Math.max(...opts.bars.map((bar) => bar.tokens), 1);
  const gap = opts.bars.length > 20 ? 2 : opts.bars.length > 10 ? 5 : 8;
  const barW = Math.max(
    2,
    (opts.width - gap * Math.max(opts.bars.length - 1, 0)) / opts.bars.length,
  );
  const stride = opts.bars.length > 20 ? 5 : 1;

  return opts.bars
    .map((bar, index) => {
      const isZero = bar.tokens <= 0;
      const isPeak = !isZero && bar.tokens === max;
      const barH = bar.future
        ? 0
        : isZero
          ? 4
          : Math.max(8, Math.round((bar.tokens / max) * plotH));
      const bx = opts.x + index * (barW + gap);
      const by = opts.y + topPad + (plotH - barH);
      const cx = bx + barW / 2;
      const fill = isZero ? opts.palette.barZero : isPeak ? opts.palette.barPeak : opts.palette.bar;
      const showLabel = index % stride === 0 || index === opts.bars.length - 1;
      const parts = [
        `<rect x="${bx.toFixed(1)}" y="${by.toFixed(1)}" width="${barW.toFixed(1)}" height="${barH}" rx="${Math.min(4, barW / 2).toFixed(1)}" fill="${fill}"/>`,
      ];
      if (opts.showValues && !isZero) {
        parts.push(
          svgText({
            x: cx,
            y: Math.max(opts.y + 10, by - 4),
            text: bar.tokensLabel,
            fill: opts.palette.muted,
            size: 9,
            anchor: "middle",
            font: opts.palette.fontBody,
          }),
        );
      }
      if (showLabel) {
        parts.push(
          svgText({
            x: cx,
            y: opts.y + opts.height - 3,
            text: bar.label,
            fill: opts.palette.muted,
            size: 9,
            anchor: "middle",
            font: opts.palette.fontBody,
          }),
        );
      }
      return parts.join("");
    })
    .join("");
}

export function renderHeatmapSvg(opts: {
  x: number;
  y: number;
  width: number;
  rhythm: WrappedRhythmViewModel;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const cols = opts.rhythm.heatmapColumns;
  if (cols.length === 0) {
    return { markup: "", height: 0 };
  }
  const gap = 1.6;
  const cell = Math.min(8, Math.max(4, (opts.width - gap * (cols.length - 1)) / cols.length));
  const step = cell + gap;
  const topPad = 14;
  const parts: string[] = [];

  for (const mark of opts.rhythm.heatmapMonthLabels) {
    parts.push(
      svgText({
        x: opts.x + mark.colIndex * step,
        y: opts.y + 9,
        text: mark.label,
        fill: opts.palette.muted,
        size: 8.5,
        font: opts.palette.fontBody,
      }),
    );
  }

  cols.forEach((column, colIndex) => {
    column.forEach((item, rowIndex) => {
      if (!item.inRange) {
        return;
      }
      const level = Math.min(Math.max(item.level, 0), 4);
      const source = opts.rhythm.sourceMode && item.tokens > 0 && item.topSourceColor;
      const fill = source || opts.palette.heat[level] || opts.palette.heat[0];
      const opacity = source ? SOURCE_LEVEL_OPACITY[level] : 1;
      parts.push(
        `<rect x="${(opts.x + colIndex * step).toFixed(1)}" y="${(opts.y + topPad + rowIndex * step).toFixed(1)}" width="${cell.toFixed(1)}" height="${cell.toFixed(1)}" rx="1.5" fill="${escapeXml(fill)}" fill-opacity="${opacity}"/>`,
      );
    });
  });

  let height = Math.ceil(topPad + 7 * step);
  if (opts.rhythm.sourceMode) {
    const painted = opts.rhythm.heatmapSources.filter((s) => s.hasTopDay);
    const sources = painted.length > 0 ? painted : opts.rhythm.heatmapSources;
    if (sources.length > 0) {
      const rowH = 16;
      const itemGap = 12;
      let curX = opts.x;
      let row = 0;
      for (const source of sources) {
        const label = truncateText(source.label, opts.width - 14, 10);
        const itemW = Math.min(opts.width, 10 + estimateTextWidth(label, 10));
        if (curX > opts.x && curX + itemW > opts.x + opts.width) {
          curX = opts.x;
          row += 1;
        }
        const y = opts.y + height + 13 + row * rowH;
        parts.push(
          `<circle cx="${(curX + 3).toFixed(1)}" cy="${(y - 3).toFixed(1)}" r="3" fill="${escapeXml(source.color)}"/>`,
          svgText({
            x: curX + 10,
            y,
            text: label,
            fill: opts.palette.fg,
            size: 10,
            font: opts.palette.fontBody,
          }),
        );
        curX += itemW + itemGap;
      }
      height += (row + 1) * rowH + 3;
    }
  }
  if (opts.rhythm.cursorHeatmapOverlay) {
    const noteY = opts.y + height + 14;
    parts.push(
      svgText({
        x: opts.x,
        y: noteY,
        text: truncateText(
          t("热力图已叠加 Cursor 账号活跃，不计入上方本机总 Token 与活跃天数"),
          opts.width,
          9.5,
        ),
        fill: opts.palette.muted,
        size: 9.5,
        font: opts.palette.fontBody,
      }),
    );
    height += 18;
  }
  return { markup: parts.join(""), height };
}

export function renderCalendarGridSvg(opts: {
  x: number;
  y: number;
  width: number;
  rhythm: WrappedRhythmViewModel;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const weeks = opts.rhythm.calendarWeeks;
  if (weeks.length === 0) {
    return { markup: "", height: 0 };
  }
  const gap = 4;
  const colW = (opts.width - gap * 6) / 7;
  const rowH = 22;
  const parts: string[] = [];

  opts.rhythm.weekdayShortLabels.forEach((label, idx) => {
    parts.push(
      svgText({
        x: opts.x + idx * (colW + gap) + colW / 2,
        y: opts.y + 10,
        text: label,
        fill: opts.palette.muted,
        size: 9.5,
        weight: 600,
        anchor: "middle",
        font: opts.palette.fontBody,
      }),
    );
  });

  weeks.forEach((week, rowIdx) => {
    week.forEach((cell, colIdx) => {
      if (!cell.inRange) {
        return;
      }
      const cx = opts.x + colIdx * (colW + gap);
      const cy = opts.y + 18 + rowIdx * (rowH + gap);
      const level = Math.min(Math.max(cell.level, 0), 4);
      const fill = opts.palette.heat[level] ?? opts.palette.heat[0];
      parts.push(
        `<rect x="${cx.toFixed(1)}" y="${cy.toFixed(1)}" width="${colW.toFixed(1)}" height="${rowH}" rx="6" fill="${fill}"/>`,
      );
      parts.push(
        svgText({
          x: cx + colW / 2,
          y: cy + 14.5,
          text: cell.dayNum,
          fill: level >= 3 ? opts.palette.bg : opts.palette.fg,
          size: 10,
          weight: 600,
          anchor: "middle",
          font: opts.palette.fontBody,
        }),
      );
    });
  });

  const height = 18 + weeks.length * (rowH + gap);
  return { markup: parts.join(""), height };
}
