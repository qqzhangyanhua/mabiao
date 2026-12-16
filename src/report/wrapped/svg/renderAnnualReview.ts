import { t } from "../../../i18n/runtime";
import type { WrappedAnnualReviewViewModel } from "../../../lib/wrappedAnnualCopy";
import type { WrappedReportTable } from "../../../types";
import type { WrappedSvgPalette } from "./palette";
import { estimateTextWidth, svgPanelRect, svgPill, svgText, truncateText } from "./primitives";

type PanelBox = {
  x: number;
  y: number;
  width: number;
  palette: WrappedSvgPalette;
};

function monthlyOpacity(days: number): number {
  if (days <= 0) return 0;
  return Math.min(0.9, Math.max(0.2, (days / 31) * 0.88));
}

export function renderReportTable(
  { x, y, width, palette }: PanelBox,
  table: WrappedReportTable | null,
  note?: string,
): { markup: string; height: number } {
  const padding = 16;
  const contentWidth = width - padding * 2;
  const lines = Math.max(1, ...(table?.rows.flat().map((cell) => cell.split("\n").length) ?? []));
  const hasBars = Boolean(table?.barRatios?.length);
  const rowHeight = hasBars
    ? 36
    : lines === 2 && (table?.rows.length ?? 0) >= 5
      ? 38
      : 30 + (lines - 1) * 16;
  let height = table ? 62 + rowHeight * table.rows.length : 12;
  const parts: string[] = [];

  if (table) {
    parts.push(
      `<rect x="${x + padding}" y="${y + 14}" width="3" height="11" rx="1.5" fill="${palette.accent}"/>`,
      svgText({
        x: x + padding + 9,
        y: y + 24,
        text: table.title,
        fill: palette.titleFg,
        size: 12,
        weight: 700,
        letterSpacing: 0.6,
        font: palette.fontBody,
      }),
    );
    const labelWidth =
      contentWidth * (table.labelRatio ?? (table.columns.length === 2 ? 0.58 : 0.34));
    const valueWidth = table.monthlyActivity
      ? (contentWidth - labelWidth - 58) / 12
      : (contentWidth - labelWidth) / (table.columns.length - 1);
    [table.columns, ...table.rows].forEach((row, rowIndex) => {
      const isHeader = rowIndex === 0;
      const dataRowIndex = rowIndex - 1;
      const isPeakRow = !isHeader && table.highlightRowIndex === dataRowIndex;
      const barRatio = !isHeader ? table.barRatios?.[dataRowIndex] : undefined;
      const trend = !isHeader ? (table.changeTrends?.[dataRowIndex] ?? null) : null;
      const rowY = y + 51 + rowIndex * rowHeight;
      if (isHeader) {
        parts.push(
          `<rect x="${x + padding - 4}" y="${rowY - 17}" width="${contentWidth + 8}" height="24" rx="7" fill="${palette.tableHeadBg}"/>`,
        );
      } else if (isPeakRow) {
        parts.push(
          `<rect x="${x + padding - 4}" y="${rowY - 19}" width="${contentWidth + 8}" height="${rowHeight - 2}" rx="7" fill="${palette.tablePeakBg}"/>`,
        );
      }
      if (!isHeader && dataRowIndex > 0) {
        parts.push(
          `<line x1="${x + padding}" y1="${rowY - 20}" x2="${x + width - padding}" y2="${rowY - 20}" stroke="${palette.line}"/>`,
        );
      }
      row.forEach((cell, columnIndex) => {
        const isLabel = columnIndex === 0;
        const month = table.monthlyActivity && columnIndex > 0 && columnIndex <= 12;
        const right = table.monthlyActivity && columnIndex === 13;
        const isLastCol = columnIndex === row.length - 1;
        const size = month ? 10 : isHeader ? 11.5 : 13.5;
        const cellX = x + padding + labelWidth + (columnIndex - 1) * valueWidth;

        if (month && !isHeader && cell) {
          const days = Number(cell);
          if (days > 0) {
            parts.push(
              `<rect x="${cellX}" y="${rowY - 14}" width="${valueWidth - 1}" height="20" rx="3" fill="${palette.accent}" fill-opacity="${monthlyOpacity(days).toFixed(2)}"/>`,
            );
          }
        }

        if (!isHeader && columnIndex === 1 && barRatio !== undefined) {
          const trackW = Math.min(92, Math.max(40, valueWidth - 10));
          const trackX = cellX + valueWidth - trackW;
          const fillW = Math.round((Math.min(100, Math.max(0, barRatio)) / 100) * trackW);
          parts.push(
            `<rect x="${trackX.toFixed(1)}" y="${rowY + 5}" width="${trackW.toFixed(1)}" height="4" rx="2" fill="${palette.track}"/>`,
            fillW > 0
              ? `<rect x="${trackX.toFixed(1)}" y="${rowY + 5}" width="${fillW}" height="4" rx="2" fill="${isPeakRow ? palette.accentSecondary : palette.accent}"/>`
              : "",
          );
        }

        if (!isHeader && isLastCol && trend) {
          const pillFill =
            trend === "up" ? palette.posBg : trend === "down" ? palette.negBg : palette.chipBg;
          const pillText =
            trend === "up" ? palette.pos : trend === "down" ? palette.neg : palette.soft;
          const pillW = Math.min(valueWidth - 2, Math.max(42, estimateTextWidth(cell, 11.5) + 14));
          const pillX = cellX + valueWidth - pillW;
          parts.push(
            `<rect x="${pillX.toFixed(1)}" y="${rowY - 14}" width="${pillW.toFixed(1)}" height="20" rx="10" fill="${pillFill}"/>`,
            svgText({
              x: pillX + pillW / 2,
              y: rowY - 0.5,
              text: truncateText(cell, pillW - 8, 11.5),
              fill: pillText,
              size: 11.5,
              weight: 700,
              anchor: "middle",
              font: palette.fontBody,
            }),
          );
          return;
        }

        const displayCell = month && !isHeader && cell && Number(cell) === 0 ? "·" : cell;
        displayCell.split("\n").forEach((line, index) => {
          parts.push(
            svgText({
              x: isLabel
                ? x + padding
                : right
                  ? x + width - padding
                  : cellX + valueWidth * (month ? 0.5 : 1),
              y: rowY + index * 15,
              text: truncateText(
                line,
                (isLabel ? labelWidth : right ? 58 : valueWidth) - (month ? 1 : 4),
                index > 0 ? 11 : size,
              ),
              fill:
                isHeader
                  ? palette.soft
                  : index > 0
                    ? palette.muted
                    : isPeakRow && (isLabel || columnIndex === 1)
                      ? palette.accentSecondary
                      : columnIndex === 1 && !month
                        ? palette.accentFg
                        : palette.fg,
              size: index > 0 ? 11 : size,
              weight: isHeader || isLabel || columnIndex === 1 ? 700 : 500,
              anchor: isLabel ? "start" : month ? "middle" : "end",
              font: palette.fontBody,
            }),
          );
        });
      });
    });
  }

  if (note) {
    parts.push(
      svgText({
        x: x + padding,
        y: y + height + 12,
        text: truncateText(note, contentWidth, 12),
        fill: palette.muted,
        size: 12,
        font: palette.fontBody,
      }),
    );
    height += 26;
  }

  return {
    markup: svgPanelRect({ x, y, width, height, palette }) + parts.join(""),
    height,
  };
}

export function renderAnnualReviewSection(
  { x, y, width, palette }: PanelBox,
  review: WrappedAnnualReviewViewModel,
): { markup: string; height: number } {
  let cursorY = y;
  const parts: string[] = [];

  const mainPill = svgPill({ x, y: cursorY, text: t("年度回顾"), palette });
  parts.push(mainPill.markup);
  cursorY += mainPill.height + 10;

  parts.push(
    svgText({
      x,
      y: cursorY + 22,
      text: review.title,
      fill: palette.fg,
      size: 26,
      weight: 800,
      font: palette.fontDisplay,
    }),
  );
  cursorY += 34;

  if (review.summary.length > 0) {
    const stripH = 16 + review.summary.length * 19;
    parts.push(
      svgPanelRect({ x, y: cursorY, width, height: stripH, palette }),
      `<rect x="${x}" y="${cursorY + 2}" width="3.5" height="${stripH - 4}" rx="2" fill="${palette.accent}"/>`,
    );
    review.summary.forEach((text, i) => {
      parts.push(
        svgText({
          x: x + 14,
          y: cursorY + 22 + i * 19,
          text: truncateText(text, width - 26, i === 0 ? 12.5 : 11.5),
          size: i === 0 ? 12.5 : 11.5,
          weight: i === 0 ? 650 : 500,
          fill: i === 0 ? palette.fg : palette.soft,
          font: palette.fontBody,
        }),
      );
    });
    cursorY += stripH + 12;
  }

  const comparison = renderReportTable(
    { x, y: cursorY, width, palette },
    review.comparison,
    review.comparisonNote,
  );
  parts.push(comparison.markup);

  return {
    markup: parts.join(""),
    height: cursorY - y + comparison.height,
  };
}
