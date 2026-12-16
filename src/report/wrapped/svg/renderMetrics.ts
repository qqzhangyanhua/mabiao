import type { WrappedMetricCard } from "../../../lib/wrappedMetricCopy";
import type { WrappedSvgPalette } from "./palette";
import { svgText, svgWrappedText, wrapText } from "./primitives";
import { renderReportTable } from "./renderAnnualReview";

export function renderMetricsSection(
  { x, y, width, palette }: { x: number; y: number; width: number; palette: WrappedSvgPalette },
  card: WrappedMetricCard,
): { markup: string; height: number } {
  const title = svgText({
    x,
    y: y + 26,
    text: card.title,
    size: 26,
    weight: 800,
    fill: palette.fg,
    font: palette.fontDisplay,
  });
  const gap = 14;
  const wide = width >= 800 && card.tables.length === 2;
  const panelWidth = wide ? (width - gap) / 2 : width;
  const parts = [title];
  let bottom = y + 42;
  card.tables.forEach((table, index) => {
    const blockY = wide ? y + 42 : bottom;
    const tableX = wide ? x + (panelWidth + gap) * index : x;
    const block = renderReportTable({ x: tableX, y: blockY, width: panelWidth, palette }, table);
    parts.push(block.markup);
    bottom = Math.max(bottom, blockY + block.height + gap);
  });
  for (const note of card.notes) {
    const lines = wrapText(note, width, 12, 6);
    parts.push(
      svgWrappedText({
        x,
        y: bottom + 10,
        lines,
        lineHeight: 16,
        size: 12,
        fill: palette.muted,
        font: palette.fontBody,
      }),
    );
    bottom += lines.length * 16 + 4;
  }
  return { markup: parts.join(""), height: bottom - y };
}
