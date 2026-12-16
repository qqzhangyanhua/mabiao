import { t } from "../../../i18n/runtime";
import type {
  WrappedAnnualJourneyViewModel,
  WrappedAnnualMomentsViewModel,
  WrappedPersonaSpectrumItem,
} from "../../../lib/wrappedCopy";
import type { WrappedSvgPalette } from "./palette";
import {
  estimateTextWidth,
  svgPanelRect,
  svgPill,
  svgText,
  svgWrappedText,
  truncateText,
  wrapText,
} from "./primitives";

function svgSecondaryPill(opts: {
  x: number;
  y: number;
  text: string;
  palette: WrappedSvgPalette;
}): { markup: string; width: number; height: number } {
  const { palette } = opts;
  const width = Math.max(48, Math.ceil(estimateTextWidth(opts.text, 11) + 20));
  const height = 22;
  const markup = [
    `<rect x="${opts.x.toFixed(1)}" y="${opts.y.toFixed(1)}" width="${width}" height="${height}" rx="11" fill="${palette.accentSecondaryBg}" stroke="${palette.accentSecondaryBorder}" stroke-width="1"/>`,
    svgText({
      x: opts.x + width / 2,
      y: opts.y + 15,
      text: opts.text,
      fill: palette.accentSecondary,
      size: 11,
      weight: 700,
      anchor: "middle",
      font: palette.fontBody,
    }),
  ].join("");
  return { markup, width, height };
}

export function renderPersonaSpectrumSvg(opts: {
  x: number;
  y: number;
  width: number;
  spectrum: WrappedPersonaSpectrumItem[];
  palette: WrappedSvgPalette;
  compact?: boolean;
}): { markup: string; height: number } {
  const { spectrum, palette } = opts;
  if (spectrum.length === 0) return { markup: "", height: 0 };

  const cols = 2;
  const rows = Math.ceil(spectrum.length / cols);
  const rowH = opts.compact ? 28 : 32;
  const panelH = 38 + rows * rowH;
  const innerW = opts.width - 32;
  const colGap = 14;
  const colW = (innerW - colGap) / 2;

  const parts: string[] = [
    svgPanelRect({ x: opts.x, y: opts.y, width: opts.width, height: panelH, palette }),
    `<rect x="${opts.x + 16}" y="${opts.y + 13}" width="3" height="11" rx="1.5" fill="${palette.accent}"/>`,
    svgText({
      x: opts.x + 25,
      y: opts.y + 22,
      text: t("五维开发风格光谱"),
      fill: palette.titleFg,
      size: 11.5,
      weight: 750,
      letterSpacing: 0.6,
      font: palette.fontBody,
    }),
  ];

  spectrum.forEach((item, index) => {
    const isFullRow = index === spectrum.length - 1 && spectrum.length % 2 === 1;
    const col = index % cols;
    const row = Math.floor(index / cols);
    const cellX = opts.x + 16 + (isFullRow ? 0 : col * (colW + colGap));
    const cellW = isFullRow ? innerW : colW;
    const cellY = opts.y + 34 + row * rowH;
    const score = Math.max(0, Math.min(100, Math.round(item.score)));
    const fillW = Math.max(6, Math.round((score / 100) * cellW));

    parts.push(
      svgText({
        x: cellX,
        y: cellY + 10,
        text: truncateText(item.label, cellW - 34, 11),
        fill: palette.soft,
        size: 11,
        weight: 600,
        font: palette.fontBody,
      }),
      svgText({
        x: cellX + cellW,
        y: cellY + 10,
        text: String(score),
        fill: palette.fg,
        size: 11,
        weight: 750,
        anchor: "end",
        font: palette.fontBody,
      }),
      `<rect x="${cellX.toFixed(1)}" y="${(cellY + 15).toFixed(1)}" width="${cellW.toFixed(1)}" height="6" rx="3" fill="${palette.track}"/>`,
      `<rect x="${cellX.toFixed(1)}" y="${(cellY + 15).toFixed(1)}" width="${fillW}" height="6" rx="3" fill="${index % 2 === 0 ? palette.accent : palette.accentSecondary}"/>`,
    );
  });

  return { markup: parts.join(""), height: panelH };
}

export function renderAnnualMomentsSection(opts: {
  x: number;
  y: number;
  width: number;
  moments: WrappedAnnualMomentsViewModel;
  palette: WrappedSvgPalette;
  compact?: boolean;
}): { markup: string; height: number } {
  const { moments, palette } = opts;
  const parts: string[] = [];
  let cursorY = opts.y;

  const pill = svgPill({ x: opts.x, y: cursorY, text: t("年度回顾"), palette });
  parts.push(pill.markup);
  cursorY += pill.height + 10;

  parts.push(
    svgText({
      x: opts.x,
      y: cursorY + 22,
      text: truncateText(moments.title, opts.width, 25),
      fill: palette.fg,
      size: 25,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: opts.x,
      y: cursorY + 42,
      text: truncateText(moments.subtitle, opts.width, 12.5),
      fill: palette.soft,
      size: 12.5,
      font: palette.fontBody,
    }),
  );
  cursorY += 56;

  const twoCols = opts.width >= 560 || opts.compact === true;
  const gap = 10;
  const cols = twoCols ? 2 : 1;
  const cardW = twoCols ? (opts.width - gap) / 2 : opts.width;
  const cardH = opts.compact ? 104 : 114;

  moments.medals.forEach((medal, idx) => {
    const col = idx % cols;
    const row = Math.floor(idx / cols);
    const cx = opts.x + col * (cardW + gap);
    const cy = cursorY + row * (cardH + gap);
    const isSec = medal.accent === "secondary";
    const badge = isSec
      ? svgSecondaryPill({ x: cx + 14, y: cy + 12, text: medal.badge, palette })
      : svgPill({ x: cx + 14, y: cy + 12, text: medal.badge, palette });
    const descLines = wrapText(medal.description, cardW - 28, 11.5, 2);

    parts.push(
      svgPanelRect({
        x: cx,
        y: cy,
        width: cardW,
        height: cardH,
        palette,
        stroke: isSec ? palette.accentSecondaryBorder : palette.border,
      }),
      `<rect x="${cx.toFixed(1)}" y="${(cy + 3).toFixed(1)}" width="3.5" height="${cardH - 6}" rx="1.75" fill="${isSec ? palette.accentSecondary : palette.accent}"/>`,
      badge.markup,
      svgText({
        x: cx + cardW - 14,
        y: cy + 27,
        text: truncateText(medal.meta, Math.max(60, cardW - badge.width - 36), 10.5),
        fill: palette.muted,
        size: 10.5,
        weight: 600,
        anchor: "end",
        font: palette.fontBody,
      }),
      svgText({
        x: cx + 14,
        y: cy + 60,
        text: truncateText(medal.value, cardW - 28, opts.compact ? 19 : 21),
        fill: palette.fg,
        size: opts.compact ? 19 : 21,
        weight: 800,
        font: palette.fontDisplay,
      }),
      svgWrappedText({
        x: cx + 14,
        y: cy + 80,
        lines: descLines,
        lineHeight: 15,
        fill: palette.soft,
        size: 11.5,
        font: palette.fontBody,
      }),
    );
  });

  const totalRows = Math.ceil(moments.medals.length / cols);
  cursorY += totalRows * cardH + Math.max(0, totalRows - 1) * gap;

  return { markup: parts.join(""), height: cursorY - opts.y };
}

function renderPartnersPanelSvg(opts: {
  x: number;
  y: number;
  width: number;
  journey: WrappedAnnualJourneyViewModel;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const { journey, palette } = opts;
  const innerW = opts.width - 32;
  const gap = 10;
  const padding = 16;
  const single = journey.partners.length === 1;
  const cardW = single ? innerW : (innerW - gap) / 2;
  const cardH = 108;

  const monthlyText = journey.monthlyModelsNote
    ? journey.monthlyTieNote
      ? `${journey.monthlyModelsNote}   ${journey.monthlyTieNote}`
      : journey.monthlyModelsNote
    : null;
  const monthlyLines = monthlyText ? wrapText(monthlyText, innerW, 11, 2) : [];
  const monthlyBlockH = monthlyLines.length > 0 ? 14 + monthlyLines.length * 16 : 0;
  const panelH = padding * 2 + cardH + monthlyBlockH;

  const parts: string[] = [
    svgPanelRect({ x: opts.x, y: opts.y, width: opts.width, height: panelH, palette }),
  ];

  journey.partners.slice(0, 2).forEach((partner, idx) => {
    const cx = opts.x + 16 + idx * (cardW + gap);
    const cy = opts.y + padding;
    const isSec = partner.accent === "secondary";
    const pill = isSec
      ? svgSecondaryPill({ x: cx + 12, y: cy + 10, text: partner.roleBadge, palette })
      : svgPill({ x: cx + 12, y: cy + 10, text: partner.roleBadge, palette });
    const noteLines = wrapText(partner.note, cardW - 24, 11, 2);

    parts.push(
      svgPanelRect({
        x: cx,
        y: cy,
        width: cardW,
        height: cardH,
        palette,
        fill: isSec ? palette.tablePeakBg : palette.chipBg,
        stroke: isSec ? palette.accentSecondaryBorder : palette.border,
        radius: 12,
      }),
      pill.markup,
      svgText({
        x: cx + 12,
        y: cy + 52,
        text: truncateText(partner.modelName, cardW - 24, 14.5),
        fill: palette.fg,
        size: 14.5,
        weight: 800,
        font: palette.fontDisplay,
      }),
      svgText({
        x: cx + 12,
        y: cy + 70,
        text: truncateText(partner.headlineStat, cardW - 24, 11.5),
        fill: isSec ? palette.accentSecondary : palette.accentFg,
        size: 11.5,
        weight: 700,
        font: palette.fontBody,
      }),
      svgWrappedText({
        x: cx + 12,
        y: cy + 87,
        lines: noteLines,
        lineHeight: 14,
        fill: palette.soft,
        size: 11,
        font: palette.fontBody,
      }),
    );
  });

  if (monthlyLines.length > 0) {
    const lineY = opts.y + padding + cardH + 10;
    parts.push(
      `<line x1="${opts.x + 16}" y1="${lineY}" x2="${opts.x + opts.width - 16}" y2="${lineY}" stroke="${palette.line}" stroke-dasharray="3 3"/>`,
      svgWrappedText({
        x: opts.x + 16,
        y: lineY + 16,
        lines: monthlyLines,
        lineHeight: 15,
        fill: palette.soft,
        size: 11,
        font: palette.fontBody,
      }),
    );
  }

  return { markup: parts.join(""), height: panelH };
}

export function renderAnnualJourneySection(opts: {
  x: number;
  y: number;
  width: number;
  journey: WrappedAnnualJourneyViewModel;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const { journey, palette } = opts;
  const parts: string[] = [];
  let cursorY = opts.y;

  const p1 = svgPill({ x: opts.x, y: cursorY, text: t("年度回顾"), palette });
  const p2 = svgSecondaryPill({
    x: opts.x + p1.width + 8,
    y: cursorY,
    text: journey.partnerStyleBadge,
    palette,
  });
  parts.push(p1.markup, p2.markup);
  cursorY += p1.height + 10;

  parts.push(
    svgText({
      x: opts.x,
      y: cursorY + 22,
      text: truncateText(journey.title, opts.width, 24),
      fill: palette.fg,
      size: 24,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: opts.x,
      y: cursorY + 42,
      text: truncateText(journey.subtitle, opts.width, 12.5),
      fill: palette.soft,
      size: 12.5,
      font: palette.fontBody,
    }),
  );
  cursorY += 56;

  const partners = renderPartnersPanelSvg({ x: opts.x, y: cursorY, width: opts.width, journey, palette });
  parts.push(partners.markup);
  cursorY += partners.height;

  return { markup: parts.join(""), height: cursorY - opts.y };
}
