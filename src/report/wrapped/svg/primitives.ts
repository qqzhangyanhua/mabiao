export { renderLabeledBarsSvg, renderHeatmapSvg, renderCalendarGridSvg } from "./rhythmCharts";
import type {
  WrappedCircadianViewModel,
  WrappedKpiItem,
  WrappedSourceItem,
} from "../../../lib/wrappedCopy";
import type { WrappedSvgPalette } from "./palette";

// eslint-disable-next-line no-control-regex -- 主动剔除 XML 1.0 非法控制字符，保证任何对话摘录都能产出可解析 SVG
const XML_CONTROL_CHARS = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F]/g;

/** 严格转义 XML 特殊字符并移除控制字符，确保任意用户文本都不破坏 SVG 解析。 */
export function escapeXml(raw: string): string {
  return raw
    .replace(XML_CONTROL_CHARS, "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function charWidthUnits(ch: string): number {
  const code = ch.codePointAt(0) ?? 0;
  if (
    (code >= 0x2e80 && code <= 0x9fff) ||
    (code >= 0xac00 && code <= 0xd7af) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xff00 && code <= 0xffef) ||
    code >= 0x1f000
  ) {
    return 1.02;
  }
  if (ch === " " || ch === "i" || ch === "l" || ch === "I" || ch === "." || ch === ",") {
    return 0.34;
  }
  if (code >= 65 && code <= 90) {
    return 0.68;
  }
  return 0.56;
}

export function estimateTextWidth(text: string, fontSize: number): number {
  let units = 0;
  for (const ch of text) {
    units += charWidthUnits(ch);
  }
  return Math.ceil(units * fontSize);
}

/** 面向 CJK 与英文混合文本的纯计算折行器（零 DOM 依赖）。 */
export function wrapText(
  raw: string,
  maxWidth: number,
  fontSize: number,
  maxLines = 4,
): string[] {
  const normalized = raw.replace(/\s+/g, " ").trim();
  if (!normalized) {
    return [];
  }
  const lines: string[] = [];
  let current = "";
  let currentWidth = 0;

  for (const ch of normalized) {
    const chWidth = charWidthUnits(ch) * fontSize;
    if (current.length > 0 && currentWidth + chWidth > maxWidth) {
      lines.push(current.trimEnd());
      if (lines.length >= maxLines) {
        const last = lines[maxLines - 1] ?? "";
        lines[maxLines - 1] = last.length > 1 ? `${last.slice(0, -1)}…` : `${last}…`;
        return lines;
      }
      current = ch === " " ? "" : ch;
      currentWidth = ch === " " ? 0 : chWidth;
    } else {
      current += ch;
      currentWidth += chWidth;
    }
  }
  if (current.trim().length > 0) {
    lines.push(current.trim());
  }
  return lines;
}

export function truncateText(raw: string, maxWidth: number, fontSize: number): string {
  const lines = wrapText(raw, maxWidth, fontSize, 1);
  return lines[0] ?? "";
}

export function svgText(opts: {
  x: number;
  y: number;
  text: string;
  fill: string;
  size: number;
  weight?: number;
  font?: string;
  anchor?: "start" | "middle" | "end";
  letterSpacing?: number;
  opacity?: number;
}): string {
  const attrs = [
    `x="${opts.x.toFixed(1)}"`,
    `y="${opts.y.toFixed(1)}"`,
    `fill="${escapeXml(opts.fill)}"`,
    `font-size="${opts.size}"`,
    opts.weight ? `font-weight="${opts.weight}"` : "",
    opts.font ? `font-family="${escapeXml(opts.font)}"` : "",
    opts.anchor ? `text-anchor="${opts.anchor}"` : "",
    opts.letterSpacing ? `letter-spacing="${opts.letterSpacing}"` : "",
    opts.opacity != null ? `fill-opacity="${opts.opacity}"` : "",
  ]
    .filter(Boolean)
    .join(" ");
  return `<text ${attrs}>${escapeXml(opts.text)}</text>`;
}

export function svgWrappedText(opts: {
  x: number;
  y: number;
  lines: string[];
  lineHeight: number;
  fill: string;
  size: number;
  weight?: number;
  font?: string;
  anchor?: "start" | "middle" | "end";
}): string {
  if (opts.lines.length === 0) {
    return "";
  }
  const attrs = [
    `x="${opts.x.toFixed(1)}"`,
    `y="${opts.y.toFixed(1)}"`,
    `fill="${escapeXml(opts.fill)}"`,
    `font-size="${opts.size}"`,
    opts.weight ? `font-weight="${opts.weight}"` : "",
    opts.font ? `font-family="${escapeXml(opts.font)}"` : "",
    opts.anchor ? `text-anchor="${opts.anchor}"` : "",
  ]
    .filter(Boolean)
    .join(" ");
  const spans = opts.lines
    .map(
      (line, index) =>
        `<tspan x="${opts.x.toFixed(1)}" dy="${index === 0 ? 0 : opts.lineHeight}">${escapeXml(line)}</tspan>`,
    )
    .join("");
  return `<text ${attrs}>${spans}</text>`;
}

export function svgBrandPromoPill(opts: {
  x: number;
  y: number;
  text: string;
  bg: string;
  border: string;
  fg: string;
  font: string;
  alignRight?: boolean;
}): { markup: string; width: number; height: number; left: number } {
  const height = 22;
  const width = Math.max(96, Math.ceil(estimateTextWidth(opts.text, 11.5) + 36));
  const left = opts.alignRight ? opts.x - width : opts.x;
  const iconX = left + 9;
  const iconY = opts.y + 5.5;
  const fg = escapeXml(opts.fg);
  const markup = [
    `<rect x="${left.toFixed(1)}" y="${opts.y.toFixed(1)}" width="${width}" height="${height}" rx="11" fill="${escapeXml(opts.bg)}" stroke="${escapeXml(opts.border)}" stroke-width="1"/>`,
    `<g transform="translate(${iconX.toFixed(1)}, ${iconY.toFixed(1)}) scale(0.6875)">`,
    `<rect x="2" y="2" width="5" height="5" rx="1" fill="none" stroke="${fg}" stroke-width="1.6"/>`,
    `<rect x="9" y="2" width="5" height="5" rx="1" fill="none" stroke="${fg}" stroke-width="1.6"/>`,
    `<rect x="2" y="9" width="5" height="5" rx="1" fill="none" stroke="${fg}" stroke-width="1.6"/>`,
    `<rect x="9.5" y="9.5" width="4" height="4" rx="1" fill="${fg}"/>`,
    `</g>`,
    svgText({
      x: left + 25,
      y: opts.y + 15,
      text: opts.text,
      fill: opts.fg,
      size: 11.5,
      weight: 750,
      font: opts.font,
      letterSpacing: 0.2,
    }),
  ].join("");
  return { markup, width, height, left };
}

export function svgSignatureChip(opts: {
  x: number;
  y: number;
  maxWidth: number;
  text: string;
  bg: string;
  border: string;
  fg: string;
  font: string;
}): { markup: string; width: number } {
  if (opts.maxWidth < 44) {
    return { markup: "", width: 0 };
  }
  const label = truncateText(opts.text, opts.maxWidth - 18, 11);
  const width = Math.min(opts.maxWidth, Math.max(40, Math.ceil(estimateTextWidth(label, 11) + 18)));
  const markup = [
    `<rect x="${opts.x.toFixed(1)}" y="${opts.y.toFixed(1)}" width="${width}" height="22" rx="11" fill="${escapeXml(opts.bg)}" stroke="${escapeXml(opts.border)}" stroke-width="1"/>`,
    svgText({
      x: opts.x + width / 2,
      y: opts.y + 14.8,
      text: label,
      fill: opts.fg,
      size: 11,
      weight: 650,
      anchor: "middle",
      font: opts.font,
    }),
  ].join("");
  return { markup, width };
}

export function svgPill(opts: {
  x: number;
  y: number;
  text: string;
  palette: WrappedSvgPalette;
  subtle?: boolean;
  tone?: "default" | "subtle" | "meltdown";
  fontSize?: number;
}): { markup: string; width: number; height: number } {
  const fontSize = opts.fontSize ?? 11;
  const height = fontSize + 12;
  const padX = 10;
  const width = Math.max(40, estimateTextWidth(opts.text, fontSize) + padX * 2);
  const resolvedTone = opts.tone ?? (opts.subtle ? "subtle" : "default");
  const bg =
    resolvedTone === "meltdown"
      ? opts.palette.negBg
      : resolvedTone === "subtle"
        ? opts.palette.chipBg
        : opts.palette.pillBg;
  const stroke =
    resolvedTone === "meltdown"
      ? opts.palette.neg
      : resolvedTone === "subtle"
        ? opts.palette.line
        : opts.palette.pillBorder;
  const fg =
    resolvedTone === "meltdown"
      ? opts.palette.neg
      : resolvedTone === "subtle"
        ? opts.palette.soft
        : opts.palette.accentFg;
  const markup = [
    `<rect x="${opts.x.toFixed(1)}" y="${opts.y.toFixed(1)}" width="${width}" height="${height}" rx="${(height / 2).toFixed(1)}" fill="${bg}" stroke="${stroke}" stroke-width="1"/>`,
    svgText({
      x: opts.x + padX,
      y: opts.y + height - 6.5,
      text: opts.text,
      fill: fg,
      size: fontSize,
      weight: 650,
      font: opts.palette.fontBody,
    }),
  ].join("");
  return { markup, width, height };
}

export function svgPanelRect(opts: {
  x: number;
  y: number;
  width: number;
  height: number;
  palette: WrappedSvgPalette;
  fill?: string;
  stroke?: string;
  radius?: number;
}): string {
  return `<rect x="${opts.x.toFixed(1)}" y="${opts.y.toFixed(1)}" width="${opts.width.toFixed(1)}" height="${opts.height.toFixed(1)}" rx="${opts.radius ?? opts.palette.panelRadius}" fill="${opts.fill ?? opts.palette.panel}" stroke="${opts.stroke ?? opts.palette.line}" stroke-width="1"/>`;
}

export function svgDocumentDefs(
  palette: WrappedSvgPalette,
  width: number,
  height: number,
  idPrefix: string,
): string {
  const dotsPattern = palette.terminalDots
    ? `<pattern id="${idPrefix}-dots" width="18" height="18" patternUnits="userSpaceOnUse"><circle cx="2" cy="2" r="1" fill="rgba(52, 211, 153, 0.11)"/></pattern>`
    : "";
  return `<defs>
    <clipPath id="${idPrefix}-clip"><rect x="0" y="0" width="${width}" height="${height}" rx="${palette.cardRadius}"/></clipPath>
    <radialGradient id="${idPrefix}-g1" cx="16%" cy="10%" r="55%"><stop offset="0%" stop-color="${palette.glowPrimary}"/><stop offset="100%" stop-color="${palette.glowPrimary}" stop-opacity="0"/></radialGradient>
    <radialGradient id="${idPrefix}-g2" cx="86%" cy="22%" r="48%"><stop offset="0%" stop-color="${palette.glowSecondary}"/><stop offset="100%" stop-color="${palette.glowSecondary}" stop-opacity="0"/></radialGradient>
    <linearGradient id="${idPrefix}-persona" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="${palette.personaGradStart}"/><stop offset="100%" stop-color="${palette.personaGradEnd}"/></linearGradient>
    <linearGradient id="${idPrefix}-clock" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="${palette.clockGradStart}"/><stop offset="100%" stop-color="${palette.clockGradEnd}"/></linearGradient>
    ${dotsPattern}
  </defs>`;
}

export function svgBackdrop(
  palette: WrappedSvgPalette,
  width: number,
  height: number,
  idPrefix: string,
): string {
  const parts = [
    `<g clip-path="url(#${idPrefix}-clip)">`,
    `<rect x="0" y="0" width="${width}" height="${height}" rx="${palette.cardRadius}" fill="${palette.bg}"/>`,
    `<rect x="0" y="0" width="${width}" height="${height}" fill="url(#${idPrefix}-g1)"/>`,
    `<rect x="0" y="0" width="${width}" height="${height}" fill="url(#${idPrefix}-g2)"/>`,
    palette.terminalDots
      ? `<rect x="0" y="0" width="${width}" height="${height}" fill="url(#${idPrefix}-dots)"/>`
      : "",
    `</g>`,
    `<rect x="0.5" y="0.5" width="${width - 1}" height="${height - 1}" rx="${palette.cardRadius}" fill="none" stroke="${palette.border}" stroke-width="1"/>`,
  ];
  return parts.filter(Boolean).join("");
}

export function renderKpiRow(opts: {
  x: number;
  y: number;
  width: number;
  kpis: WrappedKpiItem[];
  palette: WrappedSvgPalette;
  notes?: (string | null)[];
  compact?: boolean;
}): { markup: string; height: number } {
  const count = Math.max(opts.kpis.length, 1);
  const gap = 10;
  const colW = (opts.width - gap * (count - 1)) / count;
  const hasNotes = opts.notes?.some(Boolean) ?? false;
  const height = (opts.compact ? 58 : 66) + (hasNotes ? 14 : 0);
  const parts: string[] = [];

  opts.kpis.forEach((kpi, index) => {
    const cx = opts.x + index * (colW + gap);
    parts.push(
      svgPanelRect({
        x: cx,
        y: opts.y,
        width: colW,
        height,
        palette: opts.palette,
        radius: Math.min(14, opts.palette.panelRadius),
      }),
    );
    parts.push(
      svgText({
        x: cx + 12,
        y: opts.y + 20,
        text: truncateText(kpi.label, colW - 24, 11),
        fill: opts.palette.muted,
        size: 11,
        weight: 600,
        font: opts.palette.fontBody,
      }),
    );
    parts.push(
      svgText({
        x: cx + 12,
        y: opts.y + (opts.compact ? 45 : 49),
        text: truncateText(kpi.value, colW - 24, opts.compact ? 18 : 21),
        fill: opts.palette.fg,
        size: opts.compact ? 18 : 21,
        weight: 750,
        font: opts.palette.fontDisplay,
      }),
    );
    const note = opts.notes?.[index];
    if (note) {
      parts.push(
        svgText({
          x: cx + 12,
          y: opts.y + height - 8,
          text: truncateText(note, colW - 24, 10),
          fill: opts.palette.muted,
          size: 10,
          font: opts.palette.fontBody,
        }),
      );
    }
  });

  return { markup: parts.join(""), height };
}

export function renderShareBarPanel(opts: {
  x: number;
  y: number;
  width: number;
  title: string;
  sources: WrappedSourceItem[];
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const innerW = opts.width - 32;
  const legendItems = opts.sources;
  const legendRowH = legendItems.length > 6 ? 16 : 18;
  const legendRows = Math.max(1, Math.ceil(legendItems.length / 3));
  const height = 56 + legendRows * legendRowH;
  const parts: string[] = [
    svgPanelRect({ x: opts.x, y: opts.y, width: opts.width, height, palette: opts.palette }),
    svgText({
      x: opts.x + 16,
      y: opts.y + 22,
      text: opts.title,
      fill: opts.palette.muted,
      size: 11,
      weight: 700,
      font: opts.palette.fontBody,
      letterSpacing: 1,
    }),
    `<rect x="${opts.x + 16}" y="${opts.y + 32}" width="${innerW}" height="10" rx="5" fill="${opts.palette.track}"/>`,
  ];

  let segX = opts.x + 16;
  const barEndX = opts.x + 16 + innerW;
  const totalPct = Math.max(
    opts.sources.reduce((sum, item) => sum + Math.max(item.pct, 0), 0),
    1,
  );
  opts.sources.forEach((source) => {
    const remaining = barEndX - segX;
    if (remaining <= 0 || source.pct <= 0) {
      return;
    }
    const segW = Math.min(remaining, Math.max(2, (source.pct / totalPct) * innerW));
    parts.push(
      `<rect x="${segX.toFixed(1)}" y="${opts.y + 32}" width="${segW.toFixed(1)}" height="10" rx="3" fill="${escapeXml(source.color)}"/>`,
    );
    segX += segW;
  });

  const colW = innerW / 3;
  legendItems.forEach((source, index) => {
    const row = Math.floor(index / 3);
    const col = index % 3;
    const lx = opts.x + 16 + col * colW;
    const ly = opts.y + 58 + row * legendRowH;
    parts.push(`<circle cx="${(lx + 4).toFixed(1)}" cy="${(ly - 4).toFixed(1)}" r="4" fill="${escapeXml(source.color)}"/>`);
    parts.push(
      svgText({
        x: lx + 13,
        y: ly,
        text: truncateText(`${source.label} ${source.pctLabel}`, colW - 18, 11),
        fill: opts.palette.soft,
        size: 11,
        font: opts.palette.fontBody,
      }),
    );
  });

  return { markup: parts.join(""), height };
}

export function renderCircadianRadialSvg(opts: {
  cx: number;
  cy: number;
  radius: number;
  circadian: WrappedCircadianViewModel;
  palette: WrappedSvgPalette;
}): string {
  const innerR = opts.radius * 0.42;
  const maxLen = opts.radius * 0.5;
  const parts: string[] = [
    `<circle cx="${opts.cx}" cy="${opts.cy}" r="${innerR.toFixed(1)}" fill="none" stroke="${opts.palette.line}" stroke-width="1"/>`,
    `<circle cx="${opts.cx}" cy="${opts.cy}" r="${(innerR + maxLen * 0.5).toFixed(1)}" fill="none" stroke="${opts.palette.line}" stroke-width="1" stroke-dasharray="3 3"/>`,
    `<circle cx="${opts.cx}" cy="${opts.cy}" r="${(innerR + maxLen).toFixed(1)}" fill="none" stroke="${opts.palette.line}" stroke-width="1"/>`,
  ];

  for (const slot of opts.circadian.hourly) {
    const angle = ((slot.hour / 24) * 360 - 90) * (Math.PI / 180);
    const cos = Math.cos(angle);
    const sin = Math.sin(angle);
    const len = slot.tokens > 0 ? Math.max(8, slot.ratio * maxLen) : 4;
    const x1 = opts.cx + cos * innerR;
    const y1 = opts.cy + sin * innerR;
    const x2 = opts.cx + cos * (innerR + len);
    const y2 = opts.cy + sin * (innerR + len);
    const stroke = slot.isPeak
      ? opts.palette.circPeak
      : slot.isQuiet
        ? opts.palette.circQuiet
        : slot.tokens <= 0
          ? opts.palette.barZero
          : opts.palette.accent;
    parts.push(
      `<line x1="${x1.toFixed(1)}" y1="${y1.toFixed(1)}" x2="${x2.toFixed(1)}" y2="${y2.toFixed(1)}" stroke="${stroke}" stroke-width="${slot.isPeak ? 6 : 4.5}" stroke-linecap="round"/>`,
    );
  }

  const axisR = innerR + maxLen + 14;
  parts.push(
    svgText({ x: opts.cx, y: opts.cy - axisR + 4, text: "00", fill: opts.palette.muted, size: 10, anchor: "middle", font: opts.palette.fontBody }),
    svgText({ x: opts.cx + axisR, y: opts.cy + 4, text: "06", fill: opts.palette.muted, size: 10, anchor: "middle", font: opts.palette.fontBody }),
    svgText({ x: opts.cx, y: opts.cy + axisR + 6, text: "12", fill: opts.palette.muted, size: 10, anchor: "middle", font: opts.palette.fontBody }),
    svgText({ x: opts.cx - axisR, y: opts.cy + 4, text: "18", fill: opts.palette.muted, size: 10, anchor: "middle", font: opts.palette.fontBody }),
    svgText({
      x: opts.cx,
      y: opts.cy - 2,
      text: opts.circadian.peakWindowLabel,
      fill: opts.palette.fg,
      size: 11,
      weight: 700,
      anchor: "middle",
      font: opts.palette.fontDisplay,
    }),
    svgText({
      x: opts.cx,
      y: opts.cy + 14,
      text: opts.circadian.peakShareLabel,
      fill: opts.palette.muted,
      size: 9.5,
      anchor: "middle",
      font: opts.palette.fontBody,
    }),
  );

  return parts.join("");
}
