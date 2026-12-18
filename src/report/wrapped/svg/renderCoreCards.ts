import { t } from "../../../i18n/runtime";
import type { WrappedViewModel } from "../../../lib/wrappedCopy";
import type { WrappedSvgPalette } from "./palette";
import { renderPersonaSpectrumSvg } from "./renderAnnualHighlights";
import {
  escapeXml,
  estimateTextWidth,
  renderCalendarGridSvg,
  renderCircadianRadialSvg,
  renderHeatmapSvg,
  renderKpiRow,
  renderLabeledBarsSvg,
  renderShareBarPanel,
  svgPanelRect,
  svgPill,
  svgText,
  svgWrappedText,
  truncateText,
  wrapText,
} from "./primitives";

export type CardBox = {
  x: number;
  y: number;
  width: number;
  height: number;
  palette: WrappedSvgPalette;
  idPrefix: string;
  compact: boolean;
};

export function renderHeroBlock(opts: {
  x: number;
  y: number;
  width: number;
  tokensLabel: string;
  unit: string;
  costLabel: string | null;
  analogyLabel?: string | null;
  palette: WrappedSvgPalette;
  compact?: boolean;
}): { markup: string; height: number } {
  const hasAnalogy = Boolean(opts.analogyLabel);
  const baseHeight = opts.compact ? 94 : 112;
  const height = baseHeight + (hasAnalogy ? (opts.compact ? 18 : 22) : 0);
  const metaY = opts.y + baseHeight - 16;
  const parts = [
    svgPanelRect({
      x: opts.x,
      y: opts.y,
      width: opts.width,
      height,
      palette: opts.palette,
      radius: Math.min(20, opts.palette.panelRadius + 4),
    }),
    svgText({
      x: opts.x + 20,
      y: opts.y + (opts.compact ? 52 : 62),
      text: opts.tokensLabel,
      fill: opts.palette.fg,
      size: opts.compact ? 42 : 52,
      weight: 800,
      font: opts.palette.fontDisplay,
    }),
    svgText({
      x: opts.x + 20,
      y: metaY,
      text: opts.unit,
      fill: opts.palette.muted,
      size: 13,
      weight: 600,
      font: opts.palette.fontBody,
    }),
  ];
  if (opts.costLabel) {
    parts.push(
      svgText({
        x: opts.x + opts.width - 20,
        y: metaY,
        text: opts.costLabel,
        fill: opts.palette.accentFg,
        size: opts.compact ? 18 : 21,
        weight: 750,
        anchor: "end",
        font: opts.palette.fontDisplay,
      }),
    );
  }
  if (opts.analogyLabel) {
    parts.push(
      svgText({
        x: opts.x + 20,
        y: opts.y + height - 13,
        text: truncateText(opts.analogyLabel, opts.width - 40, opts.compact ? 11.5 : 12.5),
        fill: opts.palette.soft,
        size: opts.compact ? 11.5 : 12.5,
        weight: 550,
        font: opts.palette.fontBody,
      }),
    );
  }
  return { markup: parts.join(""), height };
}

export function renderCursorAccountBlock(opts: {
  x: number;
  y: number;
  width: number;
  cursor: NonNullable<WrappedViewModel["overview"]["cursorAccount"]>;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const lines: string[] = [];
  if (opts.cursor.modelsLabel) {
    lines.push(opts.cursor.modelsLabel);
  }
  lines.push(opts.cursor.note);
  const height = 56 + lines.length * 16;
  const val = opts.cursor.costLabel
    ? `${opts.cursor.tokensLabel} · ${opts.cursor.costLabel}`
    : opts.cursor.tokensLabel;
  const parts = [
    svgPanelRect({
      x: opts.x,
      y: opts.y,
      width: opts.width,
      height,
      palette: opts.palette,
      fill: opts.palette.cursorBg,
      stroke: opts.palette.cursorBorder,
    }),
    svgText({
      x: opts.x + 16,
      y: opts.y + 22,
      text: t("Cursor 账号用量"),
      fill: opts.palette.muted,
      size: 11,
      weight: 700,
      font: opts.palette.fontBody,
      letterSpacing: 1,
    }),
    svgText({
      x: opts.x + 16,
      y: opts.y + 44,
      text: truncateText(val, opts.width - 32, 16),
      fill: opts.palette.fg,
      size: 16,
      weight: 750,
      font: opts.palette.fontDisplay,
    }),
  ];
  lines.forEach((line, idx) => {
    parts.push(
      svgText({
        x: opts.x + 16,
        y: opts.y + 62 + idx * 16,
        text: truncateText(line, opts.width - 32, 11),
        fill: opts.palette.muted,
        size: 11,
        font: opts.palette.fontBody,
      }),
    );
  });
  return { markup: parts.join(""), height };
}

export function renderCoverCardBody(data: WrappedViewModel, box: CardBox): string {
  const { cover } = data;
  const parts: string[] = [];
  let y = box.y + (box.compact ? 14 : 64);

  const titleLines = wrapText(cover.title, box.width, box.compact ? 30 : 38, 2);
  parts.push(
    svgWrappedText({
      x: box.x,
      y: y + (box.compact ? 30 : 38),
      lines: titleLines,
      lineHeight: box.compact ? 36 : 44,
      fill: box.palette.fg,
      size: box.compact ? 30 : 38,
      weight: 800,
      font: box.palette.fontDisplay,
    }),
  );
  y += titleLines.length * (box.compact ? 36 : 44) + 14;

  parts.push(
    svgText({
      x: box.x,
      y: y + 14,
      text: data.rangeLabel,
      fill: box.palette.muted,
      size: 14,
      weight: 600,
      font: box.palette.fontBody,
    }),
  );
  if (data.inProgressLabel) {
    const rangeW = estimateTextWidth(data.rangeLabel, 14);
    const pill = svgPill({
      x: box.x + Math.min(rangeW + 12, box.width - 180),
      y: y - 2,
      text: data.inProgressLabel,
      palette: box.palette,
    });
    parts.push(pill.markup);
  }
  y += 30;

  parts.push(
    svgText({
      x: box.x,
      y: y + 14,
      text: truncateText(cover.subtitle, box.width, 15),
      fill: box.palette.soft,
      size: 15,
      font: box.palette.fontBody,
    }),
  );
  y += 34;

  const hero = renderHeroBlock({
    x: box.x,
    y,
    width: box.width,
    tokensLabel: cover.totalTokensLabel,
    unit: cover.totalUnit,
    costLabel: cover.totalCostLabel,
    analogyLabel: cover.analogyLabel,
    palette: box.palette,
    compact: box.compact,
  });
  parts.push(hero.markup);
  y += hero.height + 18;

  if (cover.sources.length > 0) {
    const items = cover.sources;
    const dense = items.length > 6;
    const cols = box.width > 640 ? (dense ? 4 : 3) : dense ? 3 : 2;
    const rowH = dense ? 28 : 34;
    const chipH = dense ? 23 : 28;
    const rows = Math.ceil(items.length / cols);
    const panelH = 44 + rows * rowH;
    parts.push(
      svgPanelRect({ x: box.x, y, width: box.width, height: panelH, palette: box.palette }),
      svgText({
        x: box.x + 16,
        y: y + 24,
        text: t("已活跃来源"),
        fill: box.palette.muted,
        size: 11,
        weight: 700,
        font: box.palette.fontBody,
        letterSpacing: 1,
      }),
    );
    const colGap = dense ? 8 : 10;
    const cellW = (box.width - 32 - (cols - 1) * colGap) / cols;
    const textSize = dense ? 11 : 12;
    const pctSize = dense ? 10 : 11;
    const textOffsetY = dense ? 15.5 : 18;
    items.forEach((source, index) => {
      const col = index % cols;
      const row = Math.floor(index / cols);
      const sx = box.x + 16 + col * (cellW + colGap);
      const sy = y + 36 + row * rowH;
      parts.push(
        `<rect x="${sx.toFixed(1)}" y="${sy.toFixed(1)}" width="${cellW.toFixed(1)}" height="${chipH}" rx="${(chipH / 2).toFixed(1)}" fill="${box.palette.chipBg}" stroke="${box.palette.line}" stroke-width="1"/>`,
        `<circle cx="${(sx + 12).toFixed(1)}" cy="${(sy + chipH / 2).toFixed(1)}" r="${dense ? 3.5 : 4.5}" fill="${escapeXml(source.color)}"/>`,
        svgText({
          x: sx + (dense ? 21 : 25),
          y: sy + textOffsetY,
          text: truncateText(source.label, cellW - (dense ? 50 : 64), textSize),
          fill: box.palette.fg,
          size: textSize,
          weight: 600,
          font: box.palette.fontBody,
        }),
        svgText({
          x: sx + cellW - 10,
          y: sy + textOffsetY,
          text: source.pctLabel,
          fill: box.palette.muted,
          size: pctSize,
          anchor: "end",
          font: box.palette.fontBody,
        }),
      );
    });
  }

  return parts.join("");
}

export function renderProjectsPanel(opts: {
  x: number;
  y: number;
  width: number;
  projects: WrappedViewModel["overview"]["projects"];
  palette: WrappedSvgPalette;
  maxItems?: number;
}): { markup: string; height: number } {
  const items = opts.projects.slice(0, opts.maxItems ?? 4);
  const maxPct = Math.max(...items.map((p) => p.sharePct), 1);
  const height = 40 + items.length * 32;
  const parts = [
    svgPanelRect({ x: opts.x, y: opts.y, width: opts.width, height, palette: opts.palette }),
    svgText({
      x: opts.x + 16,
      y: opts.y + 22,
      text: t("高频项目"),
      fill: opts.palette.muted,
      size: 11,
      weight: 700,
      font: opts.palette.fontBody,
      letterSpacing: 1,
    }),
  ];
  const barMaxW = opts.width - 32;
  items.forEach((project, idx) => {
    const py = opts.y + 38 + idx * 32;
    const fillW = Math.max(8, Math.round((project.sharePct / maxPct) * barMaxW));
    parts.push(
      svgText({
        x: opts.x + 16,
        y: py + 10,
        text: truncateText(project.label, barMaxW - 110, 12),
        fill: opts.palette.fg,
        size: 12,
        weight: 600,
        font: opts.palette.fontBody,
      }),
      svgText({
        x: opts.x + opts.width - 16,
        y: py + 10,
        text: `${project.tokensLabel} · ${project.sharePct}%`,
        fill: opts.palette.muted,
        size: 11,
        anchor: "end",
        font: opts.palette.fontBody,
      }),
      `<rect x="${opts.x + 16}" y="${py + 16}" width="${barMaxW}" height="6" rx="3" fill="${opts.palette.track}"/>`,
      `<rect x="${opts.x + 16}" y="${py + 16}" width="${fillW}" height="6" rx="3" fill="${opts.palette.accent}"/>`,
    );
  });
  return { markup: parts.join(""), height };
}

export function renderModelsPanel(opts: {
  x: number;
  y: number;
  width: number;
  models: string[];
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const tags = opts.models.slice(0, 6);
  const innerW = opts.width - 32;
  let curX = opts.x + 16;
  let curY = opts.y + 34;
  const tagParts: string[] = [];

  for (const model of tags) {
    const label = truncateText(model, innerW - 20, 11);
    const w = Math.min(innerW, Math.max(54, estimateTextWidth(label, 11) + 20));
    if (curX + w > opts.x + 16 + innerW && curX > opts.x + 16) {
      curX = opts.x + 16;
      curY += 30;
    }
    tagParts.push(
      `<rect x="${curX.toFixed(1)}" y="${curY.toFixed(1)}" width="${w}" height="24" rx="10" fill="${opts.palette.chipBg}" stroke="${opts.palette.line}" stroke-width="1"/>`,
      svgText({
        x: curX + 10,
        y: curY + 15.5,
        text: label,
        fill: opts.palette.fg,
        size: 11,
        weight: 600,
        font: opts.palette.fontBody,
      }),
    );
    curX += w + 8;
  }

  const height = curY - opts.y + 36;
  const markup = [
    svgPanelRect({ x: opts.x, y: opts.y, width: opts.width, height, palette: opts.palette }),
    svgText({
      x: opts.x + 16,
      y: opts.y + 22,
      text: t("主力模型"),
      fill: opts.palette.muted,
      size: 11,
      weight: 700,
      font: opts.palette.fontBody,
      letterSpacing: 1,
    }),
    ...tagParts,
  ].join("");
  return { markup, height };
}

export function renderOverviewCardBody(data: WrappedViewModel, box: CardBox): string {
  const { overview } = data;
  const parts: string[] = [];
  const gap = 12;

  if (box.width >= 760) {
    const leftW = Math.floor((box.width - gap) * 0.5);
    const rightX = box.x + leftW + gap;
    const rightW = box.width - leftW - gap;
    let ly = box.y;
    let ry = box.y;

    const hero = renderHeroBlock({
      x: box.x,
      y: ly,
      width: leftW,
      tokensLabel: overview.totalTokensLabel,
      unit: overview.totalUnit,
      costLabel: overview.totalCostLabel,
      palette: box.palette,
      compact: true,
    });
    parts.push(hero.markup);
    ly += hero.height + gap;

    const kpis = renderKpiRow({
      x: box.x,
      y: ly,
      width: leftW,
      kpis: overview.kpis,
      palette: box.palette,
      compact: true,
    });
    parts.push(kpis.markup);
    ly += kpis.height + gap;

    if (overview.sources.length > 0) {
      const share = renderShareBarPanel({
        x: box.x,
        y: ly,
        width: leftW,
        title: t("来源占比"),
        sources: overview.sources,
        palette: box.palette,
      });
      parts.push(share.markup);
    }

    if (overview.models.length > 0) {
      const models = renderModelsPanel({
        x: rightX,
        y: ry,
        width: rightW,
        models: overview.models,
        palette: box.palette,
      });
      parts.push(models.markup);
      ry += models.height + gap;
    }

    if (overview.projects.length > 0) {
      const projects = renderProjectsPanel({
        x: rightX,
        y: ry,
        width: rightW,
        projects: overview.projects,
        palette: box.palette,
        maxItems: 3,
      });
      parts.push(projects.markup);
      ry += projects.height + gap;
    }

    if (overview.cursorAccount) {
      const cursor = renderCursorAccountBlock({
        x: rightX,
        y: ry,
        width: rightW,
        cursor: overview.cursorAccount,
        palette: box.palette,
      });
      parts.push(cursor.markup);
    }
    return parts.join("");
  }

  let y = box.y;
  const hero = renderHeroBlock({
    x: box.x,
    y,
    width: box.width,
    tokensLabel: overview.totalTokensLabel,
    unit: overview.totalUnit,
    costLabel: overview.totalCostLabel,
    palette: box.palette,
    compact: box.compact,
  });
  parts.push(hero.markup);
  y += hero.height + gap;

  const kpis = renderKpiRow({
    x: box.x,
    y,
    width: box.width,
    kpis: overview.kpis,
    palette: box.palette,
    compact: box.compact,
  });
  parts.push(kpis.markup);
  y += kpis.height + gap;

  if (overview.sources.length > 0) {
    const share = renderShareBarPanel({
      x: box.x,
      y,
      width: box.width,
      title: t("来源占比"),
      sources: overview.sources,
      palette: box.palette,
    });
    parts.push(share.markup);
    y += share.height + gap;
  }

  if (overview.models.length > 0) {
    const models = renderModelsPanel({
      x: box.x,
      y,
      width: box.width,
      models: overview.models,
      palette: box.palette,
    });
    parts.push(models.markup);
    y += models.height + gap;
  }

  if (overview.projects.length > 0) {
    const projects = renderProjectsPanel({
      x: box.x,
      y,
      width: box.width,
      projects: overview.projects,
      palette: box.palette,
      maxItems: box.compact ? 3 : 4,
    });
    parts.push(projects.markup);
    y += projects.height + gap;
  }

  if (overview.cursorAccount) {
    const cursor = renderCursorAccountBlock({
      x: box.x,
      y,
      width: box.width,
      cursor: overview.cursorAccount,
      palette: box.palette,
    });
    parts.push(cursor.markup);
  }

  return parts.join("");
}

export function renderRhythmSection(opts: {
  x: number;
  y: number;
  width: number;
  rhythm: NonNullable<WrappedViewModel["rhythm"]>;
  palette: WrappedSvgPalette;
  compact?: boolean;
}): { markup: string; height: number } {
  const { rhythm, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 12;

  parts.push(
    svgText({
      x: opts.x,
      y: y + 24,
      text: truncateText(rhythm.title, opts.width, 24),
      fill: palette.fg,
      size: 24,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: opts.x,
      y: y + 44,
      text: truncateText(rhythm.subtitle, opts.width, 13),
      fill: palette.soft,
      size: 13,
      font: palette.fontBody,
    }),
  );
  y += 58;

  const kpis = renderKpiRow({
    x: opts.x,
    y,
    width: opts.width,
    kpis: rhythm.kpis,
    notes: [null, rhythm.streakNote, null],
    palette,
    compact: true,
  });
  parts.push(kpis.markup);
  y += kpis.height + gap;

  const isHeatmap = rhythm.layout === "year" || rhythm.layout === "custom_heatmap";
  const isCalendar = rhythm.layout === "month" || rhythm.layout === "custom_calendar";

  if (isHeatmap) {
    const hm = renderHeatmapSvg({
      x: opts.x + 16,
      y: y + 34,
      width: opts.width - 32,
      rhythm,
      palette,
    });
    const hmPanelH = hm.height + 48;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: hmPanelH, palette }),
      svgText({
        x: opts.x + 16,
        y: y + 22,
        text: t("构建热力图"),
        fill: palette.muted,
        size: 11,
        weight: 700,
        font: palette.fontBody,
        letterSpacing: 1,
      }),
      hm.markup,
    );
    y += hmPanelH + gap;
  } else if (isCalendar) {
    const cal = renderCalendarGridSvg({
      x: opts.x + 16,
      y: y + 32,
      width: opts.width - 32,
      rhythm,
      palette,
    });
    const calPanelH = cal.height + 44;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: calPanelH, palette }),
      svgText({
        x: opts.x + 16,
        y: y + 22,
        text: t("日历矩阵"),
        fill: palette.muted,
        size: 11,
        weight: 700,
        font: palette.fontBody,
        letterSpacing: 1,
      }),
      cal.markup,
    );
    y += calPanelH + gap;
  }

  const barPlotH = opts.compact ? 94 : 132;
  const barPanelH = barPlotH + 40;
  parts.push(
    svgPanelRect({ x: opts.x, y, width: opts.width, height: barPanelH, palette }),
    svgText({
      x: opts.x + 16,
      y: y + 22,
      text: rhythm.barsTitle,
      fill: palette.muted,
      size: 11,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1,
    }),
    renderLabeledBarsSvg({
      x: opts.x + 16,
      y: y + 32,
      width: opts.width - 32,
      height: barPlotH,
      bars: rhythm.bars,
      palette,
      showValues: !isHeatmap && !isCalendar && rhythm.bars.length <= 10,
    }),
  );
  y += barPanelH + gap;

  if (!isHeatmap && !isCalendar && !opts.compact) {
    const dayRows = rhythm.bars.slice(0, 7);
    const panelH = 38 + dayRows.length * 24;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: panelH, palette }),
      svgText({
        x: opts.x + 16,
        y: y + 22,
        text: t("每日主力来源"),
        fill: palette.muted,
        size: 11,
        weight: 700,
        font: palette.fontBody,
        letterSpacing: 1,
      }),
    );
    dayRows.forEach((bar, idx) => {
      const ry = y + 40 + idx * 24;
      parts.push(
        svgText({
          x: opts.x + 16,
          y: ry,
          text: bar.label,
          fill: palette.muted,
          size: 11,
          weight: 600,
          font: palette.fontBody,
        }),
      );
      if (bar.topSourceLabel && bar.topSourceColor) {
        parts.push(
          `<circle cx="${opts.x + 66}" cy="${ry - 4}" r="4" fill="${escapeXml(bar.topSourceColor)}"/>`,
          svgText({
            x: opts.x + 76,
            y: ry,
            text: bar.topSourceLabel,
            fill: palette.fg,
            size: 11.5,
            weight: 600,
            font: palette.fontBody,
          }),
          svgText({
            x: opts.x + opts.width - 16,
            y: ry,
            text: bar.tokensLabel,
            fill: palette.muted,
            size: 11,
            anchor: "end",
            font: palette.fontBody,
          }),
        );
      } else {
        parts.push(
          svgText({
            x: opts.x + 66,
            y: ry,
            text: "—",
            fill: palette.muted,
            size: 11,
            font: palette.fontBody,
          }),
        );
      }
    });
    y += panelH + gap;
  }

  return {
    markup: `<g data-rhythm-layout="${escapeXml(rhythm.layout)}">${parts.join("")}</g>`,
    height: y - opts.y,
  };
}

export function renderCircadianSection(opts: {
  x: number;
  y: number;
  width: number;
  circadian: NonNullable<WrappedViewModel["circadian"]>;
  palette: WrappedSvgPalette;
  compact?: boolean;
}): { markup: string; height: number } {
  const { circadian, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 12;

  const pill = svgPill({ x: opts.x, y, text: t("24 小时生物钟"), palette });
  parts.push(pill.markup);
  const subPill = svgPill({
    x: opts.x + pill.width + 8,
    y,
    text: circadian.chronotypeTitle,
    palette,
    subtle: true,
  });
  parts.push(subPill.markup);
  y += pill.height + 10;

  const descLines = wrapText(circadian.chronotypeDescription, opts.width, 13, 2);
  parts.push(
    svgWrappedText({
      x: opts.x,
      y: y + 14,
      lines: descLines,
      lineHeight: 19,
      fill: palette.soft,
      size: 13,
      font: palette.fontBody,
    }),
  );
  y += descLines.length * 19 + 12;

  const sideBySide = opts.width >= 560;
  if (sideBySide) {
    const chartW = 224;
    const chartH = 224;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: chartW, height: chartH, palette }),
      renderCircadianRadialSvg({
        cx: opts.x + chartW / 2,
        cy: y + chartH / 2,
        radius: 92,
        circadian,
        palette,
      }),
    );
    const rx = opts.x + chartW + gap;
    const rw = opts.width - chartW - gap;
    const kpis = renderKpiRow({
      x: rx,
      y,
      width: rw,
      kpis: [
        { label: t("峰值 4 小时"), value: circadian.peakWindowLabel },
        { label: t("最安静 3 小时"), value: circadian.quietWindowLabel },
      ],
      notes: [circadian.peakShareLabel, null],
      palette,
      compact: true,
    });
    parts.push(kpis.markup);
    const compare = renderWeekdayComparePanel({
      x: rx,
      y: y + kpis.height + gap,
      width: rw,
      circadian,
      palette,
    });
    parts.push(compare.markup);
    y += Math.max(chartH, kpis.height + gap + compare.height);
  } else {
    const chartH = opts.compact ? 210 : 254;
    parts.push(
      svgPanelRect({ x: opts.x, y, width: opts.width, height: chartH, palette }),
      renderCircadianRadialSvg({
        cx: opts.x + opts.width / 2,
        cy: y + chartH / 2,
        radius: opts.compact ? 86 : 104,
        circadian,
        palette,
      }),
    );
    y += chartH + gap;

    const kpis = renderKpiRow({
      x: opts.x,
      y,
      width: opts.width,
      kpis: [
        { label: t("峰值 4 小时"), value: circadian.peakWindowLabel },
        { label: t("最安静 3 小时"), value: circadian.quietWindowLabel },
      ],
      notes: [circadian.peakShareLabel, null],
      palette,
      compact: true,
    });
    parts.push(kpis.markup);
    y += kpis.height + gap;

    const compare = renderWeekdayComparePanel({
      x: opts.x,
      y,
      width: opts.width,
      circadian,
      palette,
    });
    parts.push(compare.markup);
    y += compare.height;
  }

  return {
    markup: `<g data-chronotype="${escapeXml(circadian.chronotypeId)}">${parts.join("")}</g>`,
    height: y - opts.y,
  };
}

function renderWeekdayComparePanel(opts: {
  x: number;
  y: number;
  width: number;
  circadian: NonNullable<WrappedViewModel["circadian"]>;
  palette: WrappedSvgPalette;
}): { markup: string; height: number } {
  const { circadian, palette } = opts;
  const barW = opts.width - 32;
  const height = 118;
  const wdW = Math.round((circadian.weekdayRatioPct / 100) * barW);
  const weW = Math.round((circadian.weekendRatioPct / 100) * barW);
  const markup = [
    svgPanelRect({ x: opts.x, y: opts.y, width: opts.width, height, palette }),
    svgText({
      x: opts.x + 16,
      y: opts.y + 22,
      text: t("工作日 vs 周末日均"),
      fill: palette.muted,
      size: 11,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1,
    }),
    svgText({ x: opts.x + 16, y: opts.y + 42, text: t("工作日日均"), fill: palette.soft, size: 11.5, font: palette.fontBody }),
    svgText({ x: opts.x + opts.width - 16, y: opts.y + 42, text: circadian.weekdayAvgLabel, fill: palette.fg, size: 11.5, weight: 700, anchor: "end", font: palette.fontBody }),
    `<rect x="${opts.x + 16}" y="${opts.y + 48}" width="${barW}" height="6" rx="3" fill="${palette.track}"/>`,
    `<rect x="${opts.x + 16}" y="${opts.y + 48}" width="${wdW}" height="6" rx="3" fill="${palette.accent}"/>`,
    svgText({ x: opts.x + 16, y: opts.y + 72, text: t("周末日均"), fill: palette.soft, size: 11.5, font: palette.fontBody }),
    svgText({ x: opts.x + opts.width - 16, y: opts.y + 72, text: circadian.weekendAvgLabel, fill: palette.fg, size: 11.5, weight: 700, anchor: "end", font: palette.fontBody }),
    `<rect x="${opts.x + 16}" y="${opts.y + 78}" width="${barW}" height="6" rx="3" fill="${palette.track}"/>`,
    `<rect x="${opts.x + 16}" y="${opts.y + 78}" width="${weW}" height="6" rx="3" fill="${palette.accentSecondary}"/>`,
    svgText({
      x: opts.x + 16,
      y: opts.y + 104,
      text: truncateText(circadian.weekdaySummaryNote, barW, 11),
      fill: palette.muted,
      size: 11,
      font: palette.fontBody,
    }),
  ].join("");
  return { markup, height };
}

export function renderLateNightSection(opts: {
  x: number;
  y: number;
  width: number;
  lateNight: NonNullable<WrappedViewModel["lateNight"]>;
  palette: WrappedSvgPalette;
  idPrefix: string;
}): { markup: string; height: number } {
  const { lateNight, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 12;

  const p1 = svgPill({ x: opts.x, y, text: lateNight.cardPill, palette });
  const p2 = svgPill({
    x: opts.x + p1.width + 8,
    y,
    text: lateNight.kindBadge,
    palette,
    subtle: true,
  });
  parts.push(p1.markup, p2.markup);
  y += p1.height + 12;

  const storyLines = wrapText(lateNight.storyHeadline, opts.width - 44, 13, 2);
  const clockH = 140 + storyLines.length * 18;
  const eyebrowW = Math.min(
    opts.width - 44,
    Math.max(96, Math.ceil(estimateTextWidth(lateNight.dateContextLabel, 11) + 22)),
  );
  const eyebrowX = opts.x + (opts.width - eyebrowW) / 2;

  parts.push(
    svgPanelRect({
      x: opts.x,
      y,
      width: opts.width,
      height: clockH,
      palette,
      fill: `url(#${opts.idPrefix}-clock)`,
      stroke: palette.border,
      radius: Math.min(20, palette.panelRadius + 4),
    }),
    `<rect x="${eyebrowX.toFixed(1)}" y="${(y + 16).toFixed(1)}" width="${eyebrowW}" height="22" rx="11" fill="${palette.chipBg}" stroke="${palette.line}" stroke-width="1"/>`,
    svgText({
      x: opts.x + opts.width / 2,
      y: y + 31,
      text: truncateText(lateNight.dateContextLabel, eyebrowW - 14, 11),
      fill: palette.accentFg,
      size: 11,
      weight: 650,
      anchor: "middle",
      font: palette.fontBody,
    }),
    svgText({
      x: opts.x + opts.width / 2,
      y: y + 102,
      text: lateNight.latestTime,
      fill: palette.fg,
      size: 64,
      weight: 800,
      anchor: "middle",
      font: palette.fontDisplay,
    }),
    svgWrappedText({
      x: opts.x + opts.width / 2,
      y: y + 132,
      lines: storyLines,
      lineHeight: 18,
      fill: palette.fg,
      size: 13,
      weight: 650,
      anchor: "middle",
      font: palette.fontBody,
    }),
  );
  y += clockH + gap;

  const kpis = renderKpiRow({
    x: opts.x,
    y,
    width: opts.width,
    kpis: lateNight.kpis,
    palette,
    compact: true,
  });
  parts.push(kpis.markup);
  y += kpis.height + gap;

  const attrH = 68;
  const attrTitle = lateNight.projectLabel ? t("关联来源与项目") : t("关联来源");
  parts.push(
    svgPanelRect({ x: opts.x, y, width: opts.width, height: attrH, palette }),
    svgText({
      x: opts.x + 16,
      y: y + 22,
      text: attrTitle,
      fill: palette.muted,
      size: 11,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1,
    }),
    `<circle cx="${opts.x + 22}" cy="${y + 45}" r="4.5" fill="${escapeXml(lateNight.sourceColor)}"/>`,
    svgText({
      x: opts.x + 33,
      y: y + 49,
      text: lateNight.sourceLabel,
      fill: palette.fg,
      size: 13,
      weight: 650,
      font: palette.fontBody,
    }),
  );
  if (lateNight.projectLabel) {
    const projPill = svgPill({
      x: opts.x + Math.min(estimateTextWidth(lateNight.sourceLabel, 13) + 48, opts.width - 170),
      y: y + 34,
      text: truncateText(lateNight.projectLabel, 150, 11),
      palette,
      subtle: true,
    });
    parts.push(projPill.markup);
  }
  y += attrH + 10;

  const noteLines = wrapText(lateNight.cutoffAnnotation, opts.width, 10.5, 2);
  parts.push(
    svgWrappedText({
      x: opts.x,
      y: y + 12,
      lines: noteLines,
      lineHeight: 15,
      fill: palette.muted,
      size: 10.5,
      font: palette.fontBody,
    }),
  );
  y += noteLines.length * 15 + 4;

  return {
    markup: `<g data-late-night-kind="${escapeXml(lateNight.kind)}">${parts.join("")}</g>`,
    height: y - opts.y,
  };
}

export function renderPersonaBannerAndTraits(opts: {
  x: number;
  y: number;
  width: number;
  persona: WrappedViewModel["persona"];
  palette: WrappedSvgPalette;
  idPrefix: string;
  maxTraits?: number;
  includeSpectrum?: boolean;
}): { markup: string; height: number } {
  const { persona, palette } = opts;
  const parts: string[] = [];
  let y = opts.y;
  const gap = 10;

  const descLines = wrapText(persona.description, opts.width - 36, 13, 3);
  const loadoutExtra = persona.loadoutLabel ? 28 : 0;
  const bannerH = 92 + descLines.length * 19 + loadoutExtra;
  parts.push(
    svgPanelRect({
      x: opts.x,
      y,
      width: opts.width,
      height: bannerH,
      palette,
      fill: `url(#${opts.idPrefix}-persona)`,
      stroke: palette.border,
      radius: Math.min(20, palette.panelRadius + 4),
    }),
  );
  const p1 = svgPill({ x: opts.x + 18, y: y + 16, text: persona.badgeLabel, palette });
  parts.push(p1.markup);
  let pillCursorX = opts.x + 18 + p1.width + 8;
  if (persona.secondaryBadge) {
    const secW = Math.max(48, Math.ceil(estimateTextWidth(persona.secondaryBadge, 11) + 20));
    if (pillCursorX + secW <= opts.x + opts.width - 18) {
      parts.push(
        `<rect x="${pillCursorX.toFixed(1)}" y="${(y + 16).toFixed(1)}" width="${secW}" height="22" rx="11" fill="${palette.accentSecondaryBg}" stroke="${palette.accentSecondaryBorder}" stroke-width="1"/>`,
        svgText({
          x: pillCursorX + secW / 2,
          y: y + 31,
          text: persona.secondaryBadge,
          fill: palette.accentSecondary,
          size: 11,
          weight: 700,
          anchor: "middle",
          font: palette.fontBody,
        }),
      );
      pillCursorX += secW + 8;
    }
  }
  const pChrono = svgPill({
    x: pillCursorX,
    y: y + 16,
    text: persona.chronotypeTitle,
    palette,
    subtle: true,
  });
  if (pillCursorX + pChrono.width <= opts.x + opts.width - 14) {
    parts.push(pChrono.markup);
  }
  parts.push(
    svgText({
      x: opts.x + 18,
      y: y + 72,
      text: truncateText(persona.title, opts.width - 36, 28),
      fill: palette.fg,
      size: 28,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgWrappedText({
      x: opts.x + 18,
      y: y + 96,
      lines: descLines,
      lineHeight: 19,
      fill: palette.soft,
      size: 13,
      font: palette.fontBody,
    }),
  );
  if (persona.loadoutLabel) {
    const loadY = y + 88 + descLines.length * 19;
    const loadText = truncateText(persona.loadoutLabel, opts.width - 56, 11);
    const loadW = Math.min(
      opts.width - 36,
      Math.max(88, Math.ceil(estimateTextWidth(loadText, 11) + 22)),
    );
    parts.push(
      `<rect x="${(opts.x + 18).toFixed(1)}" y="${loadY.toFixed(1)}" width="${loadW}" height="22" rx="11" fill="${palette.chipBg}" stroke="${palette.line}" stroke-width="1"/>`,
      svgText({
        x: opts.x + 29,
        y: loadY + 15,
        text: loadText,
        fill: palette.accentFg,
        size: 11,
        weight: 650,
        font: palette.fontBody,
      }),
    );
  }
  y += bannerH + gap;

  if (opts.includeSpectrum && persona.spectrum.length > 0) {
    const spec = renderPersonaSpectrumSvg({
      x: opts.x,
      y,
      width: opts.width,
      spectrum: persona.spectrum,
      palette,
      compact: true,
    });
    parts.push(spec.markup);
    y += spec.height + gap;
  }

  const traits = persona.traits.slice(0, opts.maxTraits ?? 4);
  for (const trait of traits) {
    const traitH = 34;
    parts.push(
      svgPanelRect({
        x: opts.x,
        y,
        width: opts.width,
        height: traitH,
        palette,
        radius: 11,
      }),
      `<circle cx="${opts.x + 16}" cy="${y + traitH / 2}" r="3.5" fill="${palette.accent}"/>`,
      svgText({
        x: opts.x + 28,
        y: y + 21,
        text: truncateText(trait, opts.width - 44, 12.5),
        fill: palette.fg,
        size: 12.5,
        font: palette.fontBody,
      }),
    );
    y += traitH + 7;
  }

  if (persona.closingQuote) {
    const quoteLines = wrapText(`“${persona.closingQuote}”`, opts.width - 36, 13, 2);
    const quoteH = 22 + quoteLines.length * 19;
    parts.push(
      svgPanelRect({
        x: opts.x,
        y,
        width: opts.width,
        height: quoteH,
        palette,
        fill: palette.pillBg,
        stroke: palette.pillBorder,
        radius: 12,
      }),
      svgWrappedText({
        x: opts.x + 18,
        y: y + 24,
        lines: quoteLines,
        lineHeight: 19,
        fill: palette.accentFg,
        size: 13,
        weight: 650,
        font: palette.fontDisplay,
      }),
    );
    y += quoteH + gap;
  }

  return { markup: parts.join(""), height: y - opts.y };
}

export function renderPersonaCardBody(data: WrappedViewModel, box: CardBox): string {
  const { persona } = data;
  const gap = 12;

  if (box.width >= 760) {
    const leftW = Math.floor((box.width - gap) * 0.52);
    const rightX = box.x + leftW + gap;
    const rightW = box.width - leftW - gap;
    const parts: string[] = [];

    const left = renderPersonaBannerAndTraits({
      x: box.x,
      y: box.y,
      width: leftW,
      persona,
      palette: box.palette,
      idPrefix: box.idPrefix,
      maxTraits: 3,
    });
    parts.push(left.markup);

    let ry = box.y;
    if (persona.spectrum.length > 0) {
      const spec = renderPersonaSpectrumSvg({
        x: rightX,
        y: ry,
        width: rightW,
        spectrum: persona.spectrum,
        palette: box.palette,
        compact: true,
      });
      parts.push(spec.markup);
      ry += spec.height + gap;
    }
    const kpis = renderKpiRow({
      x: rightX,
      y: ry,
      width: rightW,
      kpis: persona.kpis.slice(0, 2),
      palette: box.palette,
      compact: true,
    });
    parts.push(kpis.markup);
    ry += kpis.height + 8;
    if (persona.kpis.length > 2) {
      const kpis2 = renderKpiRow({
        x: rightX,
        y: ry,
        width: rightW,
        kpis: persona.kpis.slice(2, 4),
        palette: box.palette,
        compact: true,
      });
      parts.push(kpis2.markup);
    }
    return parts.join("");
  }

  const parts: string[] = [];
  let y = box.y;

  const top = renderPersonaBannerAndTraits({
    x: box.x,
    y,
    width: box.width,
    persona,
    palette: box.palette,
    idPrefix: box.idPrefix,
    maxTraits: box.compact ? 2 : 3,
  });
  parts.push(top.markup);
  y += top.height + 4;

  if (persona.spectrum.length > 0 && y + 130 <= box.y + box.height) {
    const spec = renderPersonaSpectrumSvg({
      x: box.x,
      y,
      width: box.width,
      spectrum: persona.spectrum,
      palette: box.palette,
      compact: box.compact,
    });
    parts.push(spec.markup);
    y += spec.height + 10;
  }

  if (y + 56 <= box.y + box.height) {
    const kpis = renderKpiRow({
      x: box.x,
      y,
      width: box.width,
      kpis: persona.kpis,
      palette: box.palette,
      compact: true,
    });
    parts.push(kpis.markup);
  }

  return parts.join("");
}
