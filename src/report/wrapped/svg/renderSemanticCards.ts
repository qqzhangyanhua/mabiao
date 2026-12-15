import { t } from "../../../i18n/runtime";
import type {
  WrappedDebugStoryViewModel,
  WrappedHumanMomentsViewModel,
  WrappedThemesViewModel,
  WrappedVocabularyViewModel,
} from "../../../lib/wrappedCopy";
import type { WrappedSvgPalette } from "./palette";
import {
  escapeXml,
  estimateTextWidth,
  renderKpiRow,
  svgPanelRect,
  svgPill,
  svgText,
  svgWrappedText,
  truncateText,
  wrapText,
} from "./primitives";

export function renderVocabularySection(opts: {
  x: number;
  y: number;
  width: number;
  vocabulary: WrappedVocabularyViewModel;
  palette: WrappedSvgPalette;
  compact?: boolean;
}): { markup: string; height: number } {
  const { vocabulary, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 12;

  const p1 = svgPill({ x: opts.x, y, text: t("高频词与口头禅"), palette });
  const p2 = svgPill({
    x: opts.x + p1.width + 8,
    y,
    text: vocabulary.promptStyle.title,
    palette,
    subtle: true,
  });
  parts.push(p1.markup, p2.markup);
  y += p1.height + 10;

  parts.push(
    svgText({
      x: opts.x,
      y: y + 22,
      text: truncateText(vocabulary.title, opts.width, 22),
      fill: palette.fg,
      size: 22,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: opts.x,
      y: y + 42,
      text: truncateText(vocabulary.subtitle, opts.width, 12.5),
      fill: palette.soft,
      size: 12.5,
      font: palette.fontBody,
    }),
  );
  y += 54;

  // 高频技术词词云芯片
  const innerW = opts.width - 32;
  let chipX = opts.x + 16;
  let chipY = y + 34;
  const chipParts: string[] = [];
  for (const term of vocabulary.terms.slice(0, opts.compact ? 10 : 12)) {
    const size = term.weightTier === 3 ? 13 : term.weightTier === 2 ? 11.5 : 10.5;
    const text = `${term.label} ${term.count}`;
    const w = Math.min(innerW, Math.max(54, estimateTextWidth(text, size) + 20));
    const h = size + 12;
    if (chipX + w > opts.x + 16 + innerW && chipX > opts.x + 16) {
      chipX = opts.x + 16;
      chipY += 30;
    }
    const isTop = term.weightTier === 3;
    chipParts.push(
      `<rect x="${chipX.toFixed(1)}" y="${chipY.toFixed(1)}" width="${w}" height="${h}" rx="${(h / 2).toFixed(1)}" fill="${isTop ? palette.pillBg : palette.chipBg}" stroke="${isTop ? palette.pillBorder : palette.line}" stroke-width="1"/>`,
      svgText({
        x: chipX + 10,
        y: chipY + h - 6.5,
        text: truncateText(text, w - 16, size),
        fill: isTop ? palette.accentFg : palette.fg,
        size,
        weight: isTop ? 700 : 600,
        font: palette.fontBody,
      }),
    );
    chipX += w + 8;
  }
  const cloudH = chipY - y + 38;
  parts.push(
    svgPanelRect({ x: opts.x, y, width: opts.width, height: cloudH, palette }),
    svgText({
      x: opts.x + 16,
      y: y + 22,
      text: t("高频技术词"),
      fill: palette.muted,
      size: 11,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1,
    }),
    ...chipParts,
  );
  y += cloudH + gap;

  if (vocabulary.catchphrases.length > 0) {
    const items = vocabulary.catchphrases.slice(0, opts.compact ? 3 : 4);
    const panelH = 38 + items.length * 24;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: panelH, palette }),
      svgText({
        x: opts.x + 16,
        y: y + 22,
        text: t("AI 口头禅"),
        fill: palette.muted,
        size: 11,
        weight: 700,
        font: palette.fontBody,
        letterSpacing: 1,
      }),
    );
    items.forEach((item, idx) => {
      const cy = y + 42 + idx * 24;
      parts.push(
        svgText({
          x: opts.x + 16,
          y: cy,
          text: truncateText(`“${item.label}”`, innerW - 44, 12),
          fill: palette.fg,
          size: 12,
          font: palette.fontBody,
        }),
        svgText({
          x: opts.x + opts.width - 16,
          y: cy,
          text: `×${item.count}`,
          fill: palette.accentFg,
          size: 11.5,
          weight: 700,
          anchor: "end",
          font: palette.fontBody,
        }),
      );
    });
    y += panelH + gap;
  }

  if (vocabulary.languages.length > 0) {
    const langs = vocabulary.languages.slice(0, opts.compact ? 3 : 4);
    const maxPct = Math.max(...langs.map((l) => l.sharePct), 1);
    const panelH = 38 + langs.length * 28;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: panelH, palette }),
      svgText({
        x: opts.x + 16,
        y: y + 22,
        text: t("提及编程语言"),
        fill: palette.muted,
        size: 11,
        weight: 700,
        font: palette.fontBody,
        letterSpacing: 1,
      }),
    );
    langs.forEach((lang, idx) => {
      const ly = y + 40 + idx * 28;
      const barW = Math.max(10, Math.round((lang.sharePct / maxPct) * innerW));
      parts.push(
        svgText({
          x: opts.x + 16,
          y: ly,
          text: lang.name,
          fill: palette.fg,
          size: 11.5,
          weight: 600,
          font: palette.fontBody,
        }),
        svgText({
          x: opts.x + opts.width - 16,
          y: ly,
          text: `${lang.count} · ${lang.sharePct}%`,
          fill: palette.muted,
          size: 11,
          anchor: "end",
          font: palette.fontBody,
        }),
        `<rect x="${opts.x + 16}" y="${ly + 6}" width="${innerW}" height="5" rx="2.5" fill="${palette.track}"/>`,
        `<rect x="${opts.x + 16}" y="${ly + 6}" width="${barW}" height="5" rx="2.5" fill="${palette.accent}"/>`,
      );
    });
    y += panelH + gap;
  }

  if (!opts.compact) {
    const kpis = renderKpiRow({
      x: opts.x,
      y,
      width: opts.width,
      kpis: vocabulary.promptStyle.kpis,
      palette,
      compact: true,
    });
    parts.push(kpis.markup);
    y += kpis.height + 10;
  }

  const footText = vocabulary.filteredNote
    ? `${vocabulary.coverageNote} · ${vocabulary.filteredNote}`
    : vocabulary.coverageNote;
  parts.push(
    svgText({
      x: opts.x,
      y: y + 12,
      text: truncateText(footText, opts.width, 10.5),
      fill: palette.muted,
      size: 10.5,
      font: palette.fontBody,
    }),
  );
  y += 18;

  return { markup: parts.join(""), height: y - opts.y };
}

export function renderThemesSection(opts: {
  x: number;
  y: number;
  width: number;
  themes: WrappedThemesViewModel;
  palette: WrappedSvgPalette;
  compact?: boolean;
}): { markup: string; height: number } {
  const { themes, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 12;
  const innerW = opts.width - 32;

  const p1 = svgPill({ x: opts.x, y, text: t("探索方向与阶段演进"), palette });
  const p2 = svgPill({ x: opts.x + p1.width + 8, y, text: themes.clusteredNote, palette, subtle: true });
  parts.push(p1.markup, p2.markup);
  y += p1.height + 10;

  parts.push(
    svgText({
      x: opts.x,
      y: y + 22,
      text: truncateText(themes.title, opts.width, 22),
      fill: palette.fg,
      size: 22,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: opts.x,
      y: y + 42,
      text: truncateText(themes.subtitle, opts.width, 12.5),
      fill: palette.soft,
      size: 12.5,
      font: palette.fontBody,
    }),
  );
  y += 54;

  const list = themes.themes.slice(0, opts.compact ? 3 : 4);
  const maxShare = Math.max(...list.map((item) => item.sharePct), 1);
  let rowY = y + 18;
  const rowParts: string[] = [];
  list.forEach((cluster, index) => {
    const fillW = Math.max(12, Math.round((cluster.sharePct / maxShare) * innerW));
    const meta = `${cluster.sharePct}% · ${cluster.sessionLabel}${cluster.peakLabel ? ` · ${cluster.peakLabel}` : ""}`;
    rowParts.push(
      `<circle cx="${opts.x + 21}" cy="${rowY + 8}" r="4.5" fill="${escapeXml(cluster.color)}"/>`,
      svgText({
        x: opts.x + 32,
        y: rowY + 12,
        text: truncateText(cluster.title, innerW - 150, 13),
        fill: palette.fg,
        size: 13,
        weight: 700,
        font: palette.fontBody,
      }),
      svgText({
        x: opts.x + opts.width - 16,
        y: rowY + 12,
        text: truncateText(meta, 145, 10.5),
        fill: palette.muted,
        size: 10.5,
        anchor: "end",
        font: palette.fontBody,
      }),
      `<rect x="${opts.x + 16}" y="${rowY + 19}" width="${innerW}" height="6" rx="3" fill="${palette.track}"/>`,
      `<rect x="${opts.x + 16}" y="${rowY + 19}" width="${fillW}" height="6" rx="3" fill="${escapeXml(cluster.color)}"/>`,
    );
    rowY += 32;
    if (index === 0 && cluster.summary) {
      rowParts.push(
        svgText({
          x: opts.x + 16,
          y: rowY + 10,
          text: truncateText(cluster.summary, innerW, 11.5),
          fill: palette.soft,
          size: 11.5,
          font: palette.fontBody,
        }),
      );
      rowY += 18;
    }
    const tags = [
      ...cluster.keywords.slice(0, 3),
      ...cluster.projects.slice(0, 2).map((p) => p.label),
    ];
    if (tags.length > 0) {
      rowParts.push(
        svgText({
          x: opts.x + 16,
          y: rowY + 10,
          text: truncateText(tags.join(" · "), innerW, 10.5),
          fill: palette.muted,
          size: 10.5,
          font: palette.fontBody,
        }),
      );
      rowY += 18;
    }
    rowY += 6;
  });

  const listPanelH = rowY - y + 6;
  parts.push(
    svgPanelRect({ x: opts.x, y, width: opts.width, height: listPanelH, palette }),
    ...rowParts,
  );
  y += listPanelH + gap;

  if (themes.evolution.length > 0 && themes.evolutionTitle) {
    const evoH = 122;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: evoH, palette }),
      svgText({
        x: opts.x + 16,
        y: y + 22,
        text: themes.evolutionTitle,
        fill: palette.muted,
        size: 11,
        weight: 700,
        font: palette.fontBody,
        letterSpacing: 1,
      }),
    );
    const cols = themes.evolution.slice(0, 12);
    const colGap = 6;
    const colW = (innerW - colGap * Math.max(cols.length - 1, 0)) / Math.max(cols.length, 1);
    const trackH = 52;
    cols.forEach((slot, idx) => {
      const cx = opts.x + 16 + idx * (colW + colGap);
      const fillH = Math.max(4, Math.round((slot.barPct / 100) * trackH));
      const fill = slot.dominantColor ?? palette.track;
      parts.push(
        `<rect x="${cx.toFixed(1)}" y="${y + 32}" width="${colW.toFixed(1)}" height="${trackH}" rx="4" fill="${palette.track}"/>`,
        `<rect x="${cx.toFixed(1)}" y="${y + 32 + (trackH - fillH)}" width="${colW.toFixed(1)}" height="${fillH}" rx="4" fill="${escapeXml(fill)}"/>`,
        svgText({
          x: cx + colW / 2,
          y: y + 98,
          text: slot.bucket,
          fill: palette.fg,
          size: 10,
          weight: 650,
          anchor: "middle",
          font: palette.fontBody,
        }),
        svgText({
          x: cx + colW / 2,
          y: y + 112,
          text: truncateText(
            slot.totalSessions > 0 ? (slot.dominantTitle ?? String(slot.totalSessions)) : t("无活跃"),
            colW + 4,
            9,
          ),
          fill: palette.muted,
          size: 9,
          anchor: "middle",
          font: palette.fontBody,
        }),
      );
    });
    y += evoH + gap;
  }

  return { markup: parts.join(""), height: y - opts.y };
}

export function renderDebugStorySection(opts: {
  x: number;
  y: number;
  width: number;
  debugStory: WrappedDebugStoryViewModel;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const { debugStory, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 10;
  const innerW = opts.width - 32;

  const p1 = svgPill({ x: opts.x, y, text: t("硬核排障三幕剧"), palette });
  const p2 = svgPill({ x: opts.x + p1.width + 8, y, text: debugStory.verdict.title, palette, subtle: true });
  parts.push(p1.markup, p2.markup);
  y += p1.height + 10;

  const metaParts = [debugStory.date, debugStory.sourceLabel, debugStory.projectLabel].filter(Boolean);
  parts.push(
    svgText({
      x: opts.x,
      y: y + 22,
      text: truncateText(debugStory.title, opts.width, 22),
      fill: palette.fg,
      size: 22,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: opts.x,
      y: y + 42,
      text: truncateText(`${metaParts.join(" · ")} — ${debugStory.statsLabel}`, opts.width, 12),
      fill: palette.soft,
      size: 12,
      font: palette.fontBody,
    }),
  );
  y += 54;

  for (const act of debugStory.acts.slice(0, 3)) {
    const excerptLines = wrapText(act.excerpt, innerW, 12, 3);
    const cardH = 38 + excerptLines.length * 17;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: cardH, palette }),
      svgText({
        x: opts.x + 16,
        y: y + 22,
        text: truncateText(`${act.stepLabel} · ${act.title}`, innerW - 72, 12.5),
        fill: palette.accentFg,
        size: 12.5,
        weight: 700,
        font: palette.fontBody,
      }),
      svgText({
        x: opts.x + opts.width - 16,
        y: y + 22,
        text: act.turnBadge,
        fill: palette.muted,
        size: 11,
        anchor: "end",
        font: palette.fontBody,
      }),
      svgWrappedText({
        x: opts.x + 16,
        y: y + 42,
        lines: excerptLines,
        lineHeight: 17,
        fill: palette.fg,
        size: 12,
        font: palette.fontBody,
      }),
    );
    y += cardH + gap;
  }

  const verdictLines = wrapText(debugStory.verdict.summary, innerW, 12, 2);
  const verdictH = 38 + verdictLines.length * 17;
  parts.push(
    svgPanelRect({
      x: opts.x,
      y,
      width: opts.width,
      height: verdictH,
      palette,
      fill: palette.pillBg,
      stroke: palette.pillBorder,
    }),
    svgText({
      x: opts.x + 16,
      y: y + 22,
      text: t("收官短评"),
      fill: palette.muted,
      size: 11,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1,
    }),
    svgText({
      x: opts.x + opts.width - 16,
      y: y + 22,
      text: debugStory.verdict.title,
      fill: palette.accentFg,
      size: 12,
      weight: 700,
      anchor: "end",
      font: palette.fontBody,
    }),
    svgWrappedText({
      x: opts.x + 16,
      y: y + 42,
      lines: verdictLines,
      lineHeight: 17,
      fill: palette.fg,
      size: 12,
      font: palette.fontBody,
    }),
  );
  y += verdictH + 8;

  parts.push(
    svgText({
      x: opts.x,
      y: y + 12,
      text: truncateText(debugStory.candidateNote, opts.width, 10.5),
      fill: palette.muted,
      size: 10.5,
      font: palette.fontBody,
    }),
  );
  y += 18;

  return { markup: parts.join(""), height: y - opts.y };
}

export function renderHumanMomentsSection(opts: {
  x: number;
  y: number;
  width: number;
  humanMoments: WrappedHumanMomentsViewModel;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const { humanMoments, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 10;
  const innerW = opts.width - 32;

  const p1 = svgPill({ x: opts.x, y, text: t("有趣人类发言录"), palette });
  const p2 = svgPill({ x: opts.x + p1.width + 8, y, text: humanMoments.candidateNote, palette, subtle: true });
  parts.push(p1.markup, p2.markup);
  y += p1.height + 10;

  parts.push(
    svgText({
      x: opts.x,
      y: y + 22,
      text: truncateText(humanMoments.title, opts.width, 22),
      fill: palette.fg,
      size: 22,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: opts.x,
      y: y + 42,
      text: truncateText(humanMoments.subtitle, opts.width, 12.5),
      fill: palette.soft,
      size: 12.5,
      font: palette.fontBody,
    }),
  );
  y += 54;

  for (const moment of humanMoments.moments.slice(0, 3)) {
    const meta = [moment.date, moment.sourceLabel, moment.projectLabel].filter(Boolean).join(" · ");
    const quoteLines = wrapText(`“${moment.quote}”`, innerW, 13, 3);
    const noteLines = wrapText(moment.note, innerW, 11.5, 2);
    const cardH = 44 + quoteLines.length * 19 + noteLines.length * 16 + 8;

    parts.push(svgPanelRect({ x: opts.x, y, width: opts.width, height: cardH, palette }));
    const badge = svgPill({ x: opts.x + 14, y: y + 12, text: moment.badge, palette });
    parts.push(
      badge.markup,
      svgText({
        x: opts.x + opts.width - 14,
        y: y + 27,
        text: truncateText(meta, Math.max(80, opts.width - badge.width - 42), 10.5),
        fill: palette.muted,
        size: 10.5,
        anchor: "end",
        font: palette.fontBody,
      }),
      svgWrappedText({
        x: opts.x + 16,
        y: y + 52,
        lines: quoteLines,
        lineHeight: 19,
        fill: palette.fg,
        size: 13,
        weight: 650,
        font: palette.fontDisplay,
      }),
      svgWrappedText({
        x: opts.x + 16,
        y: y + 54 + quoteLines.length * 19,
        lines: noteLines,
        lineHeight: 16,
        fill: palette.soft,
        size: 11.5,
        font: palette.fontBody,
      }),
    );
    y += cardH + gap;
  }

  return { markup: parts.join(""), height: y - opts.y };
}
