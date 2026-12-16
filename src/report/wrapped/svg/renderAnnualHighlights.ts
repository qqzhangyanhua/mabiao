import { t } from "../../../i18n/runtime";
import type { WrappedAnnualMedalKind } from "../../../lib/wrappedAnnualCards";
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

function renderMedalEmblemSvg(opts: {
  cx: number;
  cy: number;
  radius: number;
  kind: WrappedAnnualMedalKind;
  strokeColor: string;
  bgColor: string;
  ringColor: string;
  haloColor: string;
}): string {
  const { cx, cy, radius, kind, strokeColor, bgColor, ringColor, haloColor } = opts;
  const scale = (radius * 1.18) / 24;
  const tx = cx - 12 * scale;
  const ty = cy - 12 * scale;
  let glyph: string;
  switch (kind) {
    case "milestone":
      glyph = `<path d="M12 3.8l2.2 4.7 5.1.7-3.7 3.6.9 5.1-4.5-2.4-4.5 2.4.9-5.1-3.7-3.6 5.1-.7L12 3.8Z" fill="${strokeColor}" fill-opacity="0.22" stroke="${strokeColor}" stroke-width="1.6" stroke-linejoin="round"/>`;
      break;
    case "sessions":
      glyph = `<path d="M13.2 3.5L6.5 13h4.7l-.8 7.5 7.1-9.8h-4.7l.4-7.2Z" fill="${strokeColor}" fill-opacity="0.22" stroke="${strokeColor}" stroke-width="1.6" stroke-linejoin="round"/>`;
      break;
    case "streak":
      glyph = `<path d="M12.6 3.5c.6 2.8-1.4 4.4-2.4 5.9-.9 1.3-1.3 2.5-.8 3.7.7-1.4 1.9-2 2.7-2.2.2 1.8 1.5 2.9 1.5 4.8 0 1.7-1.3 3.1-3 3.1-1.9 0-3.2-1.5-3.2-3.5 0-.6.1-1.1.3-1.6-1.7 1.2-2.7 2.8-2.7 4.7 0 1.4 2.9 2.6 6.8 2.6 4.1 0 6.7-2.7 6.7-6.6 0-4.4-3-8.4-5.9-10.9Z" fill="${strokeColor}" fill-opacity="0.24" stroke="${strokeColor}" stroke-width="1.45" stroke-linejoin="round"/>`;
      break;
    case "marathon":
      glyph = `<path d="M7.5 4.8h9v4.6a4.5 4.5 0 0 1-9 0V4.8Z" fill="${strokeColor}" fill-opacity="0.22" stroke="${strokeColor}" stroke-width="1.6" stroke-linejoin="round"/><path d="M7.5 6.4H5.2a1.7 1.7 0 0 0 0 3.4h2.3M16.5 6.4h2.3a1.7 1.7 0 0 1 0 3.4h-2.3M12 13.9v3.8M8.8 19.2h6.4" fill="none" stroke="${strokeColor}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>`;
      break;
    case "peak":
      glyph = `<path d="M3.8 18.2l5.3-8.6 3.2 4.6 2.8-3.8 5.1 7.8H3.8Z" fill="${strokeColor}" fill-opacity="0.22" stroke="${strokeColor}" stroke-width="1.6" stroke-linejoin="round"/><path d="M14.8 4.4l.7 1.6 1.6.7-1.6.7-.7 1.6-.7-1.6-1.6-.7 1.6-.7.7-1.6Z" fill="${strokeColor}"/>`;
      break;
  }
  return [
    `<circle cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" r="${(radius + 3).toFixed(1)}" fill="${haloColor}"/>`,
    `<circle cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" r="${radius.toFixed(1)}" fill="${bgColor}" stroke="${ringColor}" stroke-width="1.4"/>`,
    `<g transform="translate(${tx.toFixed(1)}, ${ty.toFixed(1)}) scale(${scale.toFixed(3)})">${glyph}</g>`,
  ].join("");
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

  const p1 = svgPill({ x: opts.x, y: cursorY, text: t("年度回顾"), palette });
  const p2 = svgSecondaryPill({
    x: opts.x + p1.width + 8,
    y: cursorY,
    text: t("已解锁 {count} 枚", { count: moments.medals.length }),
    palette,
  });
  parts.push(p1.markup, p2.markup);
  cursorY += p1.height + 10;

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

  const total = moments.medals.length;
  const twoCols = total > 1 && (opts.width >= 520 || opts.compact === true);
  const gap = 11;
  const cols = twoCols ? 2 : 1;
  const colW = twoCols ? (opts.width - gap) / 2 : opts.width;
  const isCompact = opts.compact === true;
  const cardH = isCompact ? 148 : 154;
  const emblemR = isCompact ? 16 : 18;

  moments.medals.forEach((medal, idx) => {
    const isFullRow = twoCols && idx === total - 1 && total % 2 === 1;
    const col = isFullRow ? 0 : idx % cols;
    const row = Math.floor(idx / cols);
    const cx = opts.x + col * (colW + gap);
    const cy = cursorY + row * (cardH + gap);
    const cw = isFullRow ? opts.width : colW;
    const isSec = medal.accent === "secondary";
    const accentColor = isSec ? palette.accentSecondary : palette.accent;
    const accentFg = isSec ? palette.accentSecondary : palette.accentFg;
    const accentBg = isSec ? palette.accentSecondaryBg : palette.pillBg;
    const accentBorder = isSec ? palette.accentSecondaryBorder : palette.pillBorder;

    const badgeX = cx + 16 + emblemR * 2 + 12;
    const badgeMaxW = Math.max(64, cw - emblemR * 2 - 76);
    const badgeLabel = truncateText(medal.badge, badgeMaxW, 11);
    const badge = isSec
      ? svgSecondaryPill({ x: badgeX, y: cy + (isCompact ? 15 : 17), text: badgeLabel, palette })
      : svgPill({ x: badgeX, y: cy + (isCompact ? 15 : 17), text: badgeLabel, palette });
    const descLines = wrapText(medal.description, cw - 32, 11.5, 2);
    const footY = cy + cardH - 13;
    const footLineY = footY - 17;
    const valSize = isCompact ? 20 : 23;
    const clipId = `wc-medal-clip-${idx}-${Math.round(cx)}-${Math.round(cy)}`;

    parts.push(
      `<clipPath id="${clipId}"><rect x="${cx.toFixed(1)}" y="${cy.toFixed(1)}" width="${cw.toFixed(1)}" height="${cardH.toFixed(1)}" rx="18"/></clipPath>`,
      svgPanelRect({
        x: cx,
        y: cy,
        width: cw,
        height: cardH,
        palette,
        stroke: isSec ? palette.accentSecondaryBorder : palette.border,
        radius: 18,
      }),
      `<g clip-path="url(#${clipId})">`,
      `<rect x="${cx.toFixed(1)}" y="${cy.toFixed(1)}" width="${cw.toFixed(1)}" height="3" fill="${accentColor}" fill-opacity="0.92"/>`,
      `<circle cx="${(cx + cw - 10).toFixed(1)}" cy="${(cy + cardH - 10).toFixed(1)}" r="42" fill="none" stroke="${accentBorder}" stroke-width="1" stroke-opacity="0.28"/>`,
      `<circle cx="${(cx + cw - 10).toFixed(1)}" cy="${(cy + cardH - 10).toFixed(1)}" r="26" fill="${accentBg}" fill-opacity="0.24"/>`,
      `</g>`,
      renderMedalEmblemSvg({
        cx: cx + 16 + emblemR,
        cy: cy + (isCompact ? 26 : 29),
        radius: emblemR,
        kind: medal.kind,
        strokeColor: accentFg,
        bgColor: accentBg,
        ringColor: accentBorder,
        haloColor: palette.chipBg,
      }),
      badge.markup,
      svgText({
        x: cx + cw - 16,
        y: cy + (isCompact ? 32 : 35),
        text: String(idx + 1).padStart(2, "0"),
        fill: palette.muted,
        size: isCompact ? 17 : 19,
        weight: 800,
        anchor: "end",
        font: palette.fontDisplay,
        opacity: 0.42,
      }),
      svgText({
        x: cx + 16,
        y: cy + (isCompact ? 73 : 78),
        text: truncateText(medal.value, cw - 32, valSize),
        fill: palette.fg,
        size: valSize,
        weight: 800,
        font: palette.fontDisplay,
      }),
      svgWrappedText({
        x: cx + 16,
        y: cy + (isCompact ? 93 : 99),
        lines: descLines,
        lineHeight: 15,
        fill: palette.soft,
        size: 11.5,
        font: palette.fontBody,
      }),
      `<line x1="${(cx + 16).toFixed(1)}" y1="${footLineY.toFixed(1)}" x2="${(cx + cw - 16).toFixed(1)}" y2="${footLineY.toFixed(1)}" stroke="${palette.line}" stroke-dasharray="3 3"/>`,
      `<circle cx="${(cx + 19).toFixed(1)}" cy="${(footY - 3.5).toFixed(1)}" r="3" fill="${accentColor}"/>`,
      svgText({
        x: cx + 28,
        y: footY,
        text: truncateText(medal.meta, cw - 44, 10.5),
        fill: palette.muted,
        size: 10.5,
        weight: 600,
        font: palette.fontBody,
      }),
    );
  });

  const totalRows = Math.ceil(total / cols);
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
