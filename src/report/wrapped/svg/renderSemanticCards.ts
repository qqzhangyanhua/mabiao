import { t } from "../../../i18n/runtime";
import {
  selectCardHumanMoments,
  type WrappedDebugStoryViewModel,
  type WrappedHumanMomentCardItem,
  type WrappedHumanMomentsViewModel,
  type WrappedThemesViewModel,
  type WrappedVocabularyViewModel,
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

  const hasTerms = vocabulary.terms.length > 0;
  const vocabularyPill = hasTerms
    ? svgPill({ x: opts.x, y, text: t("高频词与口头禅"), palette })
    : null;
  if (vocabularyPill) parts.push(vocabularyPill.markup);
  const stylePill = svgPill({
    x: opts.x + (vocabularyPill ? vocabularyPill.width + 8 : 0),
    y,
    text: vocabulary.promptStyle.title,
    palette,
    subtle: true,
  });
  parts.push(stylePill.markup);
  y += stylePill.height + 10;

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
  );
  const captions = vocabulary.intentSummary
    ? [vocabulary.intentSummary, vocabulary.promptStyle.description]
    : [vocabulary.subtitle];
  y += 36;
  for (const caption of captions) {
    const lines = wrapText(caption, opts.width, 12.5, vocabulary.intentSummary ? 2 : 1);
    parts.push(svgWrappedText({
      x: opts.x, y: y + 6, lines, lineHeight: 18, fill: palette.soft,
      size: 12.5, font: palette.fontBody,
    }));
    y += lines.length * 18;
  }

  const innerW = opts.width - 32;
  if (hasTerms) {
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
  }

  // 用户最常发给 AI & 高频 / 命令
  const hasPrompts = vocabulary.frequentPrompts.length > 0;
  const hasCommands = vocabulary.slashCommands.length > 0;
  if (hasPrompts || hasCommands) {
    const promptChips: string[] = [];
    let px = opts.x + 16;
    let py = y + 32;
    if (hasPrompts) {
      for (const item of vocabulary.frequentPrompts.slice(0, opts.compact ? 4 : 6)) {
        const text = `“${item.label}” ×${item.count}`;
        const w = Math.min(innerW, Math.max(58, estimateTextWidth(text, 11) + 18));
        const h = 23;
        if (px + w > opts.x + 16 + innerW && px > opts.x + 16) {
          px = opts.x + 16;
          py += 27;
        }
        const isNudge = item.kind === "nudge";
        promptChips.push(
          `<rect x="${px.toFixed(1)}" y="${py.toFixed(1)}" width="${w}" height="${h}" rx="8" fill="${isNudge ? palette.pillBg : palette.chipBg}" stroke="${isNudge ? palette.pillBorder : palette.line}" stroke-width="1"/>`,
          svgText({
            x: px + 9,
            y: py + 15.5,
            text: truncateText(text, w - 14, 11),
            fill: palette.fg,
            size: 11,
            weight: 600,
            font: palette.fontBody,
          }),
        );
        px += w + 6;
      }
      py += 29;
    }
    if (hasCommands) {
      if (hasPrompts) {
        promptChips.push(
          `<line x1="${opts.x + 16}" y1="${py}" x2="${opts.x + opts.width - 16}" y2="${py}" stroke="${palette.line}" stroke-dasharray="3 3"/>`,
        );
        py += 18;
      }
      promptChips.push(
        svgText({
          x: opts.x + 16,
          y: py,
          text: t("高频 / 命令"),
          fill: palette.muted,
          size: 10.5,
          weight: 700,
          font: palette.fontBody,
          letterSpacing: 0.8,
        }),
      );
      let cx = opts.x + 16;
      let cy = py + 8;
      for (const cmd of vocabulary.slashCommands.slice(0, 5)) {
        const text = `${cmd.command} ×${cmd.count}`;
        const w = Math.min(innerW, Math.max(54, estimateTextWidth(text, 10.5) + 16));
        const h = 21;
        if (cx + w > opts.x + 16 + innerW && cx > opts.x + 16) {
          cx = opts.x + 16;
          cy += 25;
        }
        promptChips.push(
          `<rect x="${cx.toFixed(1)}" y="${cy.toFixed(1)}" width="${w}" height="${h}" rx="7" fill="${palette.accentSecondaryBg}" stroke="${palette.accentSecondaryBorder}" stroke-width="1"/>`,
          svgText({
            x: cx + 8,
            y: cy + 14,
            text: truncateText(text, w - 12, 10.5),
            fill: palette.accentSecondary,
            size: 10.5,
            weight: 650,
            font: palette.fontBody,
          }),
        );
        cx += w + 6;
      }
      py = cy + 28;
    }
    const promptPanelH = py - y + 6;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: promptPanelH, palette }),
      ...(hasPrompts
        ? [
            svgText({
              x: opts.x + 16,
              y: y + 21,
              text: t("你最常发给AI"),
              fill: palette.muted,
              size: 11,
              weight: 700,
              font: palette.fontBody,
              letterSpacing: 1,
            }),
          ]
        : []),
      ...promptChips,
    );
    y += promptPanelH + gap;
  }

  // 双向口头禅对比（你的口头禅 vs AI 口头禅）
  const hasUserCatch = vocabulary.catchphrases.length > 0;
  const hasAiCatch = vocabulary.aiCatchphrases.length > 0;
  if (hasUserCatch || hasAiCatch) {
    const dual = hasUserCatch && hasAiCatch;
    const maxItems = opts.compact ? 3 : 4;
    const userItems = vocabulary.catchphrases.slice(0, maxItems);
    const aiItems = vocabulary.aiCatchphrases.slice(0, maxItems);
    const rowCount = Math.max(userItems.length, aiItems.length);
    const panelH = 38 + rowCount * 23;
    parts.push(svgPanelRect({ x: opts.x, y, width: opts.width, height: panelH, palette }));

    if (dual) {
      const colW = (innerW - 18) / 2;
      const rightX = opts.x + 16 + colW + 18;
      parts.push(
        `<line x1="${(opts.x + 16 + colW + 9).toFixed(1)}" y1="${y + 14}" x2="${(opts.x + 16 + colW + 9).toFixed(1)}" y2="${y + panelH - 12}" stroke="${palette.line}"/>`,
        `<circle cx="${opts.x + 20}" cy="${y + 18}" r="3.5" fill="${palette.accent}"/>`,
        svgText({
          x: opts.x + 29,
          y: y + 22,
          text: t("你的口头禅"),
          fill: palette.muted,
          size: 11,
          weight: 700,
          font: palette.fontBody,
          letterSpacing: 0.8,
        }),
        `<circle cx="${(rightX + 4).toFixed(1)}" cy="${y + 18}" r="3.5" fill="${palette.accentSecondary}"/>`,
        svgText({
          x: rightX + 13,
          y: y + 22,
          text: t("AI 口头禅"),
          fill: palette.muted,
          size: 11,
          weight: 700,
          font: palette.fontBody,
          letterSpacing: 0.8,
        }),
      );
      userItems.forEach((item, idx) => {
        const cy = y + 42 + idx * 23;
        parts.push(
          svgText({
            x: opts.x + 16,
            y: cy,
            text: truncateText(`“${item.label}”`, colW - 36, 11.5),
            fill: palette.fg,
            size: 11.5,
            font: palette.fontBody,
          }),
          svgText({
            x: opts.x + 16 + colW,
            y: cy,
            text: `×${item.count}`,
            fill: palette.accentFg,
            size: 11,
            weight: 700,
            anchor: "end",
            font: palette.fontBody,
          }),
        );
      });
      aiItems.forEach((item, idx) => {
        const cy = y + 42 + idx * 23;
        parts.push(
          svgText({
            x: rightX,
            y: cy,
            text: truncateText(`“${item.label}”`, colW - 36, 11.5),
            fill: palette.fg,
            size: 11.5,
            font: palette.fontBody,
          }),
          svgText({
            x: opts.x + opts.width - 16,
            y: cy,
            text: `×${item.count}`,
            fill: palette.accentSecondary,
            size: 11,
            weight: 700,
            anchor: "end",
            font: palette.fontBody,
          }),
        );
      });
    } else {
      const items = hasUserCatch ? userItems : aiItems;
      const title = hasUserCatch ? t("你的口头禅") : t("AI 口头禅");
      const countColor = hasUserCatch ? palette.accentFg : palette.accentSecondary;
      parts.push(
        svgText({
          x: opts.x + 16,
          y: y + 22,
          text: title,
          fill: palette.muted,
          size: 11,
          weight: 700,
          font: palette.fontBody,
          letterSpacing: 1,
        }),
      );
      items.forEach((item, idx) => {
        const cy = y + 42 + idx * 23;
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
            fill: countColor,
            size: 11.5,
            weight: 700,
            anchor: "end",
            font: palette.fontBody,
          }),
        );
      });
    }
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

function renderMomentCard(opts: {
  x: number;
  y: number;
  width: number;
  innerW: number;
  moment: WrappedHumanMomentCardItem;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const { moment, palette, innerW } = opts;
  const isMeltdown = moment.tag === "meltdown";
  const meta = [moment.date, moment.sourceLabel, moment.projectLabel].filter(Boolean).join(" · ");
  const quoteLines = wrapText(`“${moment.quote}”`, innerW, 13, 3);
  const noteLines = wrapText(moment.note, innerW, 11.5, 2);
  const cardH = 44 + quoteLines.length * 19 + noteLines.length * 16 + 8;

  const badge = svgPill({
    x: opts.x + 14,
    y: opts.y + 12,
    text: moment.badge,
    palette,
    tone: isMeltdown ? "meltdown" : "default",
  });

  const parts: string[] = [
    svgPanelRect({
      x: opts.x,
      y: opts.y,
      width: opts.width,
      height: cardH,
      palette,
      fill: isMeltdown ? palette.negBg : palette.panel,
      stroke: isMeltdown ? palette.neg : palette.line,
    }),
  ];
  if (isMeltdown) {
    parts.push(
      `<rect x="${opts.x.toFixed(1)}" y="${(opts.y + 10).toFixed(1)}" width="3" height="${Math.max(12, cardH - 20).toFixed(1)}" rx="1.5" fill="${escapeXml(palette.neg)}"/>`,
    );
  }
  parts.push(
    badge.markup,
    svgText({
      x: opts.x + opts.width - 14,
      y: opts.y + 27,
      text: truncateText(meta, Math.max(80, opts.width - badge.width - 42), 10.5),
      fill: palette.muted,
      size: 10.5,
      anchor: "end",
      font: palette.fontBody,
    }),
    svgWrappedText({
      x: opts.x + 16,
      y: opts.y + 52,
      lines: quoteLines,
      lineHeight: 19,
      fill: palette.fg,
      size: 13,
      weight: 650,
      font: palette.fontDisplay,
    }),
    svgWrappedText({
      x: opts.x + 16,
      y: opts.y + 54 + quoteLines.length * 19,
      lines: noteLines,
      lineHeight: 16,
      fill: palette.soft,
      size: 11.5,
      font: palette.fontBody,
    }),
  );

  return { markup: parts.join(""), height: cardH };
}

export function renderHumanMomentsSection(opts: {
  x: number;
  y: number;
  width: number;
  humanMoments: WrappedHumanMomentsViewModel;
  palette: WrappedSvgPalette;
  longPoster?: boolean;
}): { markup: string; height: number } {
  const { humanMoments, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 10;
  const innerW = opts.width - 32;
  const meltdownOnly = humanMoments.moments.length === 0 && humanMoments.meltdowns.length > 0;

  if (opts.longPoster) {
    if (humanMoments.moments.length > 0) {
      const p1 = svgPill({ x: opts.x, y, text: t("有趣人类发言录"), palette });
      const p2 = svgPill({
        x: opts.x + p1.width + 8,
        y,
        text: humanMoments.candidateNote,
        palette,
        subtle: true,
      });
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
        const card = renderMomentCard({ x: opts.x, y, width: opts.width, innerW, moment, palette });
        parts.push(card.markup);
        y += card.height + gap;
      }
    }

    if (humanMoments.meltdowns.length > 0) {
      if (humanMoments.moments.length > 0) {
        y += 6;
      }
      const mp1 = svgPill({ x: opts.x, y, text: t("用户破防瞬间"), palette, tone: "meltdown" });
      parts.push(mp1.markup);
      if (humanMoments.meltdownCountLabel) {
        const mp2 = svgPill({
          x: opts.x + mp1.width + 8,
          y,
          text: humanMoments.meltdownCountLabel,
          palette,
          subtle: true,
        });
        parts.push(mp2.markup);
      }
      y += mp1.height + 10;

      if (meltdownOnly) {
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
      }

      for (const moment of humanMoments.meltdowns.slice(0, 2)) {
        const card = renderMomentCard({ x: opts.x, y, width: opts.width, innerW, moment, palette });
        parts.push(card.markup);
        y += card.height + gap;
      }
    }

    return { markup: parts.join(""), height: y - opts.y };
  }

  let pillX = opts.x;
  const p1 = svgPill({
    x: pillX,
    y,
    text: meltdownOnly ? t("用户破防瞬间") : t("有趣人类发言录"),
    palette,
    tone: meltdownOnly ? "meltdown" : "default",
  });
  parts.push(p1.markup);
  pillX += p1.width + 8;

  if (humanMoments.meltdownCountLabel) {
    const pMelt = svgPill({
      x: pillX,
      y,
      text: humanMoments.meltdownCountLabel,
      palette,
      tone: "meltdown",
    });
    parts.push(pMelt.markup);
    pillX += pMelt.width + 8;
  }

  const p2 = svgPill({
    x: pillX,
    y,
    text: humanMoments.candidateNote,
    palette,
    subtle: true,
  });
  if (pillX + p2.width <= opts.x + opts.width) {
    parts.push(p2.markup);
  }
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

  for (const moment of selectCardHumanMoments(humanMoments)) {
    const card = renderMomentCard({ x: opts.x, y, width: opts.width, innerW, moment, palette });
    parts.push(card.markup);
    y += card.height + gap;
  }

  return { markup: parts.join(""), height: y - opts.y };
}
