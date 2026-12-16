import { t } from "../../../i18n/runtime";
import type { WrappedAnnualCompactViewModel } from "../../../lib/wrappedAnnualCompact";
import { SOURCE_LEVEL_OPACITY } from "../../../lib/wrappedHeatmap";
import { MABIAO_SITE_URL } from "../../posterFrame";
import { shouldShowBarLabel } from "../../posterTypes";
import type { WrappedSkinId } from "../skinRegistry";
import { svgPaletteFor } from "./palette";
import {
  escapeXml,
  estimateTextWidth,
  svgBrandPromoPill,
  svgSignatureChip,
  svgText,
  svgWrappedText,
  truncateText,
  wrapText,
} from "./primitives";

const WIDTH = 640;
const PAD_X = 28;
const CONTENT_W = WIDTH - PAD_X * 2;

type CompactTheme = {
  bg: string;
  grid: string;
  card: string;
  cardBorder: string;
  pillBg: string;
  pillBorder: string;
  pillFg: string;
  lockBg: string;
  lockBorder: string;
  lockFg: string;
  subpillBg: string;
  subpillBorder: string;
  personaBg1: string;
  personaBg2: string;
  personaBorder: string;
  emblem1: string;
  emblem2: string;
  starActive: string;
  starMuted: string;
  heat: readonly [string, string, string, string, string];
};

function compactThemeFor(skinId: WrappedSkinId): CompactTheme {
  if (skinId === "wrapped-daylight") {
    return {
      bg: "#f4f7fb",
      grid: "rgba(37, 99, 235, 0.055)",
      card: "#ffffff",
      cardBorder: "#cbd8ea",
      pillBg: "#e0ecff",
      pillBorder: "#93c5fd",
      pillFg: "#1d4ed8",
      lockBg: "#ecfdf5",
      lockBorder: "#a7f3d0",
      lockFg: "#065f46",
      subpillBg: "#eef3fa",
      subpillBorder: "#d5e1f0",
      personaBg1: "#ffffff",
      personaBg2: "#e7f0ff",
      personaBorder: "#93c5fd",
      emblem1: "#2563eb",
      emblem2: "#0d9488",
      starActive: "#2563eb",
      starMuted: "#cbd5e1",
      heat: ["#e5edf6", "#bfdbfe", "#60a5fa", "#2563eb", "#0d9488"],
    };
  }
  if (skinId === "wrapped-editorial") {
    return {
      bg: "#f8f4ec",
      grid: "rgba(120, 100, 80, 0.06)",
      card: "#fffdf9",
      cardBorder: "#d9cbb8",
      pillBg: "#fae9de",
      pillBorder: "#e0a783",
      pillFg: "#9a3412",
      lockBg: "#f3efe7",
      lockBorder: "#c5b6a2",
      lockFg: "#4a3f35",
      subpillBg: "#f3ebe0",
      subpillBorder: "#dfd2c0",
      personaBg1: "#fffdf9",
      personaBg2: "#f5e6d8",
      personaBorder: "#d98c5f",
      emblem1: "#c2410c",
      emblem2: "#0f766e",
      starActive: "#c2410c",
      starMuted: "#d9cbb8",
      heat: ["#ebe3d6", "#f2c8b0", "#e69870", "#d46936", "#9a3412"],
    };
  }
  if (skinId === "wrapped-terminal") {
    return {
      bg: "#050c08",
      grid: "rgba(52, 211, 153, 0.075)",
      card: "rgba(10, 23, 16, 0.88)",
      cardBorder: "rgba(52, 211, 153, 0.32)",
      pillBg: "rgba(12, 34, 22, 0.9)",
      pillBorder: "rgba(52, 211, 153, 0.56)",
      pillFg: "#6ee7b7",
      lockBg: "rgba(12, 30, 20, 0.9)",
      lockBorder: "rgba(52, 211, 153, 0.36)",
      lockFg: "#a7f3d0",
      subpillBg: "rgba(13, 30, 21, 0.9)",
      subpillBorder: "rgba(52, 211, 153, 0.28)",
      personaBg1: "rgba(14, 38, 25, 0.95)",
      personaBg2: "rgba(6, 17, 11, 0.98)",
      personaBorder: "rgba(52, 211, 153, 0.62)",
      emblem1: "#34d399",
      emblem2: "#fbbf24",
      starActive: "#34d399",
      starMuted: "rgba(52, 211, 153, 0.25)",
      heat: [
        "rgba(52, 211, 153, 0.11)",
        "rgba(34, 197, 94, 0.35)",
        "rgba(34, 197, 94, 0.6)",
        "rgba(52, 211, 153, 0.84)",
        "#fbbf24",
      ],
    };
  }
  return {
    bg: "#070d19",
    grid: "rgba(94, 145, 200, 0.065)",
    card: "rgba(15, 24, 42, 0.82)",
    cardBorder: "rgba(132, 168, 212, 0.24)",
    pillBg: "rgba(16, 32, 54, 0.88)",
    pillBorder: "rgba(56, 189, 248, 0.56)",
    pillFg: "#67e8f9",
    lockBg: "rgba(15, 29, 44, 0.88)",
    lockBorder: "rgba(52, 211, 153, 0.36)",
    lockFg: "#a7f3d0",
    subpillBg: "rgba(22, 34, 58, 0.86)",
    subpillBorder: "rgba(132, 168, 212, 0.24)",
    personaBg1: "rgba(22, 34, 62, 0.94)",
    personaBg2: "rgba(14, 21, 40, 0.96)",
    personaBorder: "rgba(139, 108, 255, 0.7)",
    emblem1: "#22d3ee",
    emblem2: "#a855f7",
    starActive: "#67e8f9",
    starMuted: "rgba(148, 163, 198, 0.3)",
    heat: [
      "rgba(148, 163, 198, 0.14)",
      "rgba(52, 211, 153, 0.38)",
      "rgba(45, 212, 191, 0.66)",
      "#38bdf8",
      "#a855f7",
    ],
  };
}

function cardRect(x: number, y: number, w: number, h: number, theme: CompactTheme, radius = 18): string {
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${radius}" fill="${theme.card}" stroke="${theme.cardBorder}" stroke-width="1"/>`;
}

function renderCardTitleSvg(opts: {
  x: number;
  y: number;
  maxRight: number;
  title: string;
  englishTitle: string;
  fg: string;
  muted: string;
  font: string;
}): string[] {
  const maxWidth = Math.max(60, opts.maxRight - opts.x);
  const titleText = truncateText(opts.title, maxWidth, 14);
  const out = [
    svgText({
      x: opts.x,
      y: opts.y,
      text: titleText,
      fill: opts.fg,
      size: 14,
      weight: 750,
      font: opts.font,
    }),
  ];
  const sameText = opts.title.trim().toUpperCase() === opts.englishTitle.trim().toUpperCase();
  if (!sameText) {
    const enX = opts.x + estimateTextWidth(titleText, 14) + 8;
    const enMaxW = opts.maxRight - enX;
    if (enMaxW >= 24) {
      out.push(
        svgText({
          x: enX,
          y: opts.y,
          text: truncateText(opts.englishTitle, enMaxW, 9.5),
          fill: opts.muted,
          size: 9.5,
          weight: 700,
          font: opts.font,
          letterSpacing: 0.7,
        }),
      );
    }
  }
  return out;
}

/** 零 DOM 依赖纯 TypeScript 生成年报简版单图纯矢量 SVG。 */
export function renderWrappedAnnualCompactSvg(
  data: WrappedAnnualCompactViewModel,
  skinId: WrappedSkinId,
): string {
  const palette = svgPaletteFor(skinId);
  const theme = compactThemeFor(skinId);
  const { hero, partners, highlight, languageHabits, efficiency, rhythm, footer } = data;
  const parts: string[] = [];

  // 1. 顶栏（首行：推广网址徽章 + 可选个人署名 + 本机脱敏锁；次行：周期徽章 + 标题 + 进行中标注）
  const yTopbar = 22;
  const lockW = Math.max(122, estimateTextWidth(data.privacyBadge, 10.5) + 24);
  const lockX = WIDTH - PAD_X - lockW;
  const promoPill = svgBrandPromoPill({
    x: PAD_X,
    y: yTopbar + 1,
    text: MABIAO_SITE_URL,
    bg: theme.pillBg,
    border: theme.pillBorder,
    fg: theme.pillFg,
    font: palette.fontBody,
  });
  const sigStartX = PAD_X + promoPill.width + 8;
  const sigChip = data.signature
    ? svgSignatureChip({
        x: sigStartX,
        y: yTopbar + 1,
        maxWidth: lockX - sigStartX - 10,
        text: data.signature,
        bg: theme.subpillBg,
        border: theme.subpillBorder,
        fg: palette.fg,
        font: palette.fontBody,
      })
    : null;
  const yHeader = 55;
  const badgeW = Math.max(106, estimateTextWidth(data.rewindBadge, 12) + 24);
  const progW = data.inProgressLabel ? estimateTextWidth(data.inProgressLabel, 10) + 16 : 0;
  const progX = data.inProgressLabel ? WIDTH - PAD_X - progW : WIDTH - PAD_X;
  const titleX = PAD_X + badgeW + 12;
  const titleMaxW = Math.max(120, progX - titleX - 10);

  parts.push(
    promoPill.markup,
    sigChip?.markup ?? "",
    `<rect x="${lockX}" y="${yTopbar}" width="${lockW}" height="24" rx="12" fill="${theme.lockBg}" stroke="${theme.lockBorder}" stroke-width="1"/>`,
    svgText({
      x: lockX + lockW / 2,
      y: yTopbar + 15.5,
      text: data.privacyBadge,
      fill: theme.lockFg,
      size: 10,
      weight: 700,
      anchor: "middle",
      font: palette.fontBody,
      letterSpacing: 0.4,
    }),
    `<rect x="${PAD_X}" y="${yHeader}" width="${badgeW}" height="26" rx="13" fill="${theme.pillBg}" stroke="${theme.pillBorder}" stroke-width="1.4"/>`,
    svgText({
      x: PAD_X + badgeW / 2,
      y: yHeader + 17,
      text: data.rewindBadge,
      fill: theme.pillFg,
      size: 11.5,
      weight: 800,
      anchor: "middle",
      font: palette.fontBody,
      letterSpacing: 1,
    }),
    svgText({
      x: titleX,
      y: yHeader + 19,
      text: truncateText(data.title, titleMaxW, 18),
      fill: palette.fg,
      size: 18,
      weight: 800,
      font: palette.fontDisplay,
    }),
  );
  if (data.inProgressLabel) {
    parts.push(
      `<rect x="${progX}" y="${yHeader + 3}" width="${progW}" height="20" rx="10" fill="${theme.subpillBg}" stroke="${theme.subpillBorder}" stroke-width="1"/>`,
      svgText({
        x: progX + progW / 2,
        y: yHeader + 16.5,
        text: data.inProgressLabel,
        fill: palette.muted,
        size: 10,
        weight: 600,
        anchor: "middle",
        font: palette.fontBody,
      }),
    );
  }

  // 2. Hero 主卡 + 右侧人格徽章卡
  const yHero = 94;
  const heroH = 198;
  parts.push(cardRect(PAD_X, yHero, CONTENT_W, heroH, theme));

  const heroLeftW = 326;
  parts.push(
    svgText({
      x: PAD_X + 22,
      y: yHero + 34,
      text: hero.kicker,
      fill: palette.soft,
      size: 13,
      weight: 600,
      font: palette.fontBody,
    }),
    svgText({
      x: PAD_X + 22,
      y: yHero + 94,
      text: truncateText(hero.totalTokensLabel, heroLeftW, 54),
      fill: palette.fg,
      size: 54,
      weight: 800,
      font: palette.fontDisplay,
    }),
    svgText({
      x: PAD_X + 22,
      y: yHero + 128,
      text: truncateText(hero.analogyLabel, heroLeftW, 13),
      fill: palette.soft,
      size: 13,
      weight: 550,
      font: palette.fontBody,
    }),
    `<line x1="${PAD_X + 22}" y1="${yHero + 150}" x2="${PAD_X + 22 + heroLeftW}" y2="${yHero + 150}" stroke="${palette.line}" stroke-width="1"/>`,
  );

  const metaLine = [hero.activeDaysLabel, hero.sessionsLabel, hero.projectsLabel]
    .filter(Boolean)
    .join(" · ");
  parts.push(
    svgText({
      x: PAD_X + 22,
      y: yHero + 174,
      text: truncateText(metaLine, heroLeftW, 12),
      fill: palette.soft,
      size: 12,
      weight: 600,
      font: palette.fontBody,
    }),
  );

  // 右侧人格卡
  const pBoxW = 204;
  const pBoxH = 162;
  const pBoxX = PAD_X + CONTENT_W - pBoxW - 18;
  const pBoxY = yHero + 18;
  const pCx = pBoxX + pBoxW / 2;
  parts.push(
    `<rect x="${pBoxX}" y="${pBoxY}" width="${pBoxW}" height="${pBoxH}" rx="16" fill="url(#wab-persona-bg)" stroke="${theme.personaBorder}" stroke-width="1.5"/>`,
    `<g transform="translate(${pCx - 24}, ${pBoxY + 12}) scale(0.86)">`,
    `<path d="M28 6L44 14V29C44 39.5 36.8 46.5 28 50C19.2 46.5 12 39.5 12 29V14L28 6Z" fill="url(#wab-emblem)" fill-opacity="0.18" stroke="url(#wab-emblem)" stroke-width="2.2" stroke-linejoin="round"/>`,
    `<path d="M28 19L31.4 25.6L38 29L31.4 32.4L28 39L24.6 32.4L18 29L24.6 25.6L28 19Z" fill="url(#wab-emblem)"/>`,
    `</g>`,
    svgText({
      x: pCx,
      y: pBoxY + 78,
      text: hero.persona.kicker,
      fill: palette.muted,
      size: 10.5,
      weight: 600,
      anchor: "middle",
      font: palette.fontBody,
    }),
    svgText({
      x: pCx,
      y: pBoxY + 104,
      text: truncateText(hero.persona.title, pBoxW - 20, 19),
      fill: palette.fg,
      size: 19,
      weight: 800,
      anchor: "middle",
      font: palette.fontDisplay,
    }),
    svgText({
      x: pCx,
      y: pBoxY + 122,
      text: hero.persona.englishTitle,
      fill: palette.muted,
      size: 9.5,
      weight: 700,
      anchor: "middle",
      font: palette.fontBody,
      letterSpacing: 1.2,
    }),
  );

  // 星级条
  const starsW = 74;
  const starsX = pCx - starsW / 2;
  const starsY = pBoxY + 132;
  parts.push(
    `<rect x="${starsX}" y="${starsY}" width="${starsW}" height="20" rx="7" fill="${theme.subpillBg}" stroke="${theme.subpillBorder}" stroke-width="1"/>`,
  );
  for (let i = 0; i < 5; i += 1) {
    const sx = starsX + 10 + i * 13;
    const fill = i < hero.persona.stars ? theme.starActive : theme.starMuted;
    parts.push(`<circle cx="${sx}" cy="${starsY + 10}" r="3.4" fill="${fill}"/>`);
  }

  // 3. 2x2 Bento 网格
  const gap = 14;
  const colW = (CONTENT_W - gap) / 2;
  const cardH = 148;
  const yRow1 = yHero + heroH + gap;
  const yRow2 = yRow1 + cardH + gap;
  const xLeft = PAD_X;
  const xRight = PAD_X + colW + gap;

  // Card 1: 最佳拍档
  parts.push(
    cardRect(xLeft, yRow1, colW, cardH, theme),
    ...renderCardTitleSvg({
      x: xLeft + 18,
      y: yRow1 + 28,
      maxRight: xLeft + colW - 18,
      title: partners.title,
      englishTitle: partners.englishTitle,
      fg: palette.fg,
      muted: palette.muted,
      font: palette.fontBody,
    }),
    svgText({
      x: xLeft + 18,
      y: yRow1 + 64,
      text: truncateText(`${partners.topModelLabel}：${partners.topModelValue}`, colW - 36, 12),
      fill: palette.fg,
      size: 12,
      weight: 650,
      font: palette.fontBody,
    }),
    svgText({
      x: xLeft + 18,
      y: yRow1 + 86,
      text: truncateText(`${partners.topSourceLabel}：${partners.topSourceValue}`, colW - 36, 12),
      fill: palette.soft,
      size: 12,
      weight: 650,
      font: palette.fontBody,
    }),
    svgText({ x: xLeft + 18, y: yRow1 + 114, text: partners.barLabel, fill: palette.muted, size: 11, font: palette.fontBody }),
    svgText({ x: xLeft + colW - 18, y: yRow1 + 114, text: `${partners.barPct}%`, fill: theme.pillFg, size: 11.5, weight: 800, anchor: "end", font: palette.fontBody }),
    `<rect x="${xLeft + 18}" y="${yRow1 + 123}" width="${colW - 36}" height="7" rx="3.5" fill="${palette.track}"/>`,
    `<rect x="${xLeft + 18}" y="${yRow1 + 123}" width="${Math.max(8, Math.round(((colW - 36) * partners.barPct) / 100))}" height="7" rx="3.5" fill="url(#wab-bar-grad)"/>`,
  );

  // Card 2: 深夜高光 / 黄金时刻
  const hlSideOffset = Math.min(136, Math.max(96, estimateTextWidth(highlight.bigValue, 38) + 12));
  const hlSideX = xRight + 18 + hlSideOffset;
  const hlSideMaxW = Math.max(64, colW - 36 - hlSideOffset);
  parts.push(
    cardRect(xRight, yRow1, colW, cardH, theme),
    ...renderCardTitleSvg({
      x: xRight + 18,
      y: yRow1 + 28,
      maxRight: xRight + colW - 18,
      title: highlight.title,
      englishTitle: highlight.englishTitle,
      fg: palette.fg,
      muted: palette.muted,
      font: palette.fontBody,
    }),
    svgText({ x: xRight + 18, y: yRow1 + 84, text: highlight.bigValue, fill: palette.fg, size: 38, weight: 800, font: palette.fontDisplay }),
    svgText({ x: hlSideX, y: yRow1 + 66, text: truncateText(highlight.line1, hlSideMaxW, 12), fill: palette.fg, size: 12, weight: 700, font: palette.fontBody }),
    svgText({ x: hlSideX, y: yRow1 + 85, text: truncateText(highlight.line2, hlSideMaxW, 11.5), fill: palette.soft, size: 11.5, font: palette.fontBody }),
    `<rect x="${xRight + 18}" y="${yRow1 + 106}" width="${colW - 36}" height="26" rx="9" fill="${theme.subpillBg}" stroke="${theme.subpillBorder}" stroke-width="1"/>`,
    svgText({
      x: xRight + 28,
      y: yRow1 + 123,
      text: truncateText(highlight.pillText, colW - 56, 11),
      fill: palette.soft,
      size: 11,
      weight: 600,
      font: palette.fontBody,
    }),
  );

  // Card 3: 语言印记
  parts.push(
    cardRect(xLeft, yRow2, colW, cardH, theme),
    ...renderCardTitleSvg({
      x: xLeft + 18,
      y: yRow2 + 28,
      maxRight: xLeft + colW - 18,
      title: languageHabits.title,
      englishTitle: languageHabits.englishTitle,
      fg: palette.fg,
      muted: palette.muted,
      font: palette.fontBody,
    }),
  );
  let tagX = xLeft + 18;
  for (const tag of languageHabits.tags.slice(0, 3)) {
    const tw = Math.min(92, Math.max(46, estimateTextWidth(tag, 11.5) + 18));
    if (tagX + tw > xLeft + colW - 16) break;
    parts.push(
      `<rect x="${tagX}" y="${yRow2 + 44}" width="${tw}" height="25" rx="12.5" fill="${theme.subpillBg}" stroke="${theme.subpillBorder}" stroke-width="1"/>`,
      svgText({
        x: tagX + tw / 2,
        y: yRow2 + 60.5,
        text: truncateText(tag, tw - 12, 11.5),
        fill: palette.fg,
        size: 11.5,
        weight: 650,
        anchor: "middle",
        font: palette.fontBody,
      }),
    );
    tagX += tw + 7;
  }
  parts.push(
    svgText({
      x: xLeft + 18,
      y: yRow2 + 104,
      text: truncateText(`${languageHabits.primaryLabel}：${languageHabits.primaryValue}`, colW - 36, 12.5),
      fill: palette.fg,
      size: 12.5,
      weight: 650,
      font: palette.fontBody,
    }),
    svgText({
      x: xLeft + 18,
      y: yRow2 + 126,
      text: truncateText(languageHabits.secondaryText, colW - 36, 11.5),
      fill: palette.muted,
      size: 11.5,
      font: palette.fontBody,
    }),
  );

  // Card 4: 协作默契
  const effSideOffset = Math.min(136, Math.max(96, estimateTextWidth(efficiency.bigValue, 38) + 12));
  const effSideX = xRight + 18 + effSideOffset;
  const effSideMaxW = Math.max(64, colW - 36 - effSideOffset);
  parts.push(
    cardRect(xRight, yRow2, colW, cardH, theme),
    ...renderCardTitleSvg({
      x: xRight + 18,
      y: yRow2 + 28,
      maxRight: xRight + colW - 18,
      title: efficiency.title,
      englishTitle: efficiency.englishTitle,
      fg: palette.fg,
      muted: palette.muted,
      font: palette.fontBody,
    }),
    svgText({ x: xRight + 18, y: yRow2 + 82, text: efficiency.bigValue, fill: palette.fg, size: 38, weight: 800, font: palette.fontDisplay }),
    svgText({ x: effSideX, y: yRow2 + 64, text: truncateText(efficiency.labelLine1, effSideMaxW, 12), fill: palette.fg, size: 12, weight: 700, font: palette.fontBody }),
    svgText({ x: effSideX, y: yRow2 + 83, text: truncateText(efficiency.labelLine2, effSideMaxW, 11.5), fill: palette.soft, size: 11.5, font: palette.fontBody }),
    svgText({
      x: xRight + 18,
      y: yRow2 + 108,
      text: truncateText(`${efficiency.detail1Label}：${efficiency.detail1Value}`, colW - 36, 11.5),
      fill: palette.soft,
      size: 11.5,
      weight: 600,
      font: palette.fontBody,
    }),
    svgText({
      x: xRight + 18,
      y: yRow2 + 128,
      text: truncateText(`${efficiency.detail2Label}：${efficiency.detail2Value}`, colW - 36, 11.5),
      fill: palette.soft,
      size: 11.5,
      weight: 600,
      font: palette.fontBody,
    }),
  );

  // 4. 活跃节律（长周期热力图 / 短周期柱状图）
  const yRhythm = yRow2 + cardH + gap;
  const cols = rhythm.heatmapColumns;
  const useHeatmap = cols.length > 0;
  const innerHeatW = CONTENT_W - 36;
  const heatGap = 2.1;
  const heatCell = useHeatmap ? Math.min(8.4, Math.max(4, (innerHeatW - heatGap * (cols.length - 1)) / cols.length)) : 8;
  const heatStep = heatCell + heatGap;
  const heatGridH = useHeatmap ? Math.ceil(7 * heatStep) : 82;
  const rhythmH = 56 + heatGridH + (useHeatmap && rhythm.cursorHeatmapOverlay ? 18 : 0);
  const rhythmTitleMaxRight =
    WIDTH - PAD_X - 18 - estimateTextWidth(rhythm.longestStreakLabel, 12) - 12;

  parts.push(
    cardRect(PAD_X, yRhythm, CONTENT_W, rhythmH, theme),
    ...renderCardTitleSvg({
      x: PAD_X + 18,
      y: yRhythm + 26,
      maxRight: rhythmTitleMaxRight,
      title: rhythm.title,
      englishTitle: rhythm.englishTitle,
      fg: palette.fg,
      muted: palette.muted,
      font: palette.fontBody,
    }),
    svgText({ x: WIDTH - PAD_X - 18, y: yRhythm + 26, text: rhythm.longestStreakLabel, fill: palette.fg, size: 12, weight: 750, anchor: "end", font: palette.fontBody }),
  );

  const heatStartX = PAD_X + 18;
  const heatStartY = yRhythm + 38;
  if (useHeatmap) {
    cols.forEach((column, colIndex) => {
      column.forEach((item, rowIndex) => {
        if (!item.inRange) return;
        const level = Math.min(Math.max(item.level, 0), 4);
        const source = rhythm.sourceMode && item.tokens > 0 && item.topSourceColor;
        const fill = source || theme.heat[level] || theme.heat[0];
        const opacity = source ? SOURCE_LEVEL_OPACITY[level] : 1;
        parts.push(
          `<rect x="${(heatStartX + colIndex * heatStep).toFixed(1)}" y="${(heatStartY + rowIndex * heatStep).toFixed(1)}" width="${heatCell.toFixed(1)}" height="${heatCell.toFixed(1)}" rx="2" fill="${escapeXml(fill)}" fill-opacity="${opacity}"/>`,
        );
      });
    });
    for (const mark of rhythm.heatmapMonthLabels) {
      parts.push(
        svgText({
          x: heatStartX + mark.colIndex * heatStep,
          y: heatStartY + heatGridH + 10,
          text: mark.label,
          fill: palette.muted,
          size: 8.5,
          weight: 600,
          font: palette.fontBody,
        }),
      );
    }
    if (rhythm.cursorHeatmapOverlay) {
      parts.push(
        svgText({
          x: heatStartX,
          y: yRhythm + rhythmH - 10,
          text: truncateText(t("热力图已叠加 Cursor 账号活跃，不计入上方本机总 Token 与活跃天数"), innerHeatW, 10),
          fill: palette.muted,
          size: 10,
          font: palette.fontBody,
        }),
      );
    }
  } else if (rhythm.bars.length > 0) {
    const { bars } = rhythm;
    const maxVal = Math.max(...bars.map((b) => b.tokens), 1);
    const peakIndex = bars.findIndex((b) => b.tokens > 0 && b.tokens === maxVal);
    const barGap = bars.length > 20 ? 3 : bars.length > 10 ? 6 : 12;
    const barW = Math.max(4, (innerHeatW - barGap * Math.max(bars.length - 1, 0)) / bars.length);
    const topPad = 14;
    const plotH = 52;
    const showAllValues = bars.length <= 7;
    bars.forEach((bar, index) => {
      const isZero = bar.tokens <= 0;
      const isPeak = !isZero && index === peakIndex;
      const h = isZero ? 4 : Math.max(7, Math.round((bar.tokens / maxVal) * plotH));
      const bx = heatStartX + index * (barW + barGap);
      const by = heatStartY + topPad + plotH - h;
      const cx = bx + barW / 2;
      const fill = isZero ? theme.heat[0] : isPeak ? "url(#wab-bar-grad)" : theme.heat[3];
      parts.push(
        `<rect x="${bx.toFixed(1)}" y="${by.toFixed(1)}" width="${barW.toFixed(1)}" height="${h}" rx="${Math.min(4, barW / 2).toFixed(1)}" fill="${fill}"/>`,
      );
      if (!isZero && (showAllValues || isPeak)) {
        parts.push(
          svgText({
            x: cx,
            y: Math.max(heatStartY + 10, by - 4),
            text: bar.tokensLabel,
            fill: palette.soft,
            size: 9,
            weight: 700,
            anchor: "middle",
            font: palette.fontBody,
          }),
        );
      }
      if (shouldShowBarLabel(index, bars.length, 10)) {
        parts.push(
          svgText({
            x: cx,
            y: heatStartY + topPad + plotH + 13,
            text: bar.label,
            fill: palette.muted,
            size: 8.5,
            weight: 600,
            anchor: "middle",
            font: palette.fontBody,
          }),
        );
      }
    });
  }

  // 5. 底部金句（多行折行，避免截断）与本机脚注
  const yQuote = yRhythm + rhythmH + 18;
  const quoteLines = wrapText(`“${footer.quote}”`, CONTENT_W - 22, 13, 3);
  const quoteLineH = 19;
  const quoteH = Math.max(22, quoteLines.length * quoteLineH);
  parts.push(
    `<rect x="${PAD_X + 2}" y="${yQuote}" width="3" height="${quoteH}" rx="1.5" fill="url(#wab-emblem)"/>`,
    svgWrappedText({
      x: PAD_X + 16,
      y: yQuote + 15,
      lines: quoteLines,
      lineHeight: quoteLineH,
      fill: palette.fg,
      size: 13,
      weight: 600,
      font: palette.fontBody,
    }),
  );

  const yFoot = yQuote + quoteH + 16;
  const rightMetaText = truncateText(footer.rightMeta, 240, 11);
  const rightMetaW = estimateTextWidth(rightMetaText, 11);
  const leftMetaMaxW = Math.max(140, CONTENT_W - rightMetaW - 18);
  parts.push(
    `<line x1="${PAD_X}" y1="${yFoot}" x2="${WIDTH - PAD_X}" y2="${yFoot}" stroke="${palette.line}" stroke-width="1"/>`,
    svgText({
      x: PAD_X,
      y: yFoot + 22,
      text: truncateText(footer.leftMeta, leftMetaMaxW, 11),
      fill: palette.muted,
      size: 11,
      weight: 600,
      font: palette.fontBody,
    }),
    svgText({
      x: WIDTH - PAD_X,
      y: yFoot + 22,
      text: rightMetaText,
      fill: palette.muted,
      size: 11,
      weight: 600,
      anchor: "end",
      font: palette.fontBody,
    }),
  );

  const totalHeight = yFoot + 42;

  return [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${WIDTH} ${totalHeight}" width="${WIDTH}" height="${totalHeight}" data-wrapped-annual-compact="true" data-wrapped-skin="${escapeXml(palette.id)}">`,
    `<defs>`,
    `<clipPath id="wab-clip"><rect x="0" y="0" width="${WIDTH}" height="${totalHeight}" rx="26"/></clipPath>`,
    `<pattern id="wab-grid" width="28" height="28" patternUnits="userSpaceOnUse"><path d="M 28 0 L 0 0 0 28" fill="none" stroke="${theme.grid}" stroke-width="1"/></pattern>`,
    `<radialGradient id="wab-g1" cx="16%" cy="10%" r="55%"><stop offset="0%" stop-color="${palette.glowPrimary}"/><stop offset="100%" stop-color="${palette.glowPrimary}" stop-opacity="0"/></radialGradient>`,
    `<radialGradient id="wab-g2" cx="86%" cy="22%" r="48%"><stop offset="0%" stop-color="${palette.glowSecondary}"/><stop offset="100%" stop-color="${palette.glowSecondary}" stop-opacity="0"/></radialGradient>`,
    `<linearGradient id="wab-persona-bg" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="${theme.personaBg1}"/><stop offset="100%" stop-color="${theme.personaBg2}"/></linearGradient>`,
    `<linearGradient id="wab-emblem" x1="0%" y1="0%" x2="100%" y2="100%"><stop offset="0%" stop-color="${theme.emblem1}"/><stop offset="100%" stop-color="${theme.emblem2}"/></linearGradient>`,
    `<linearGradient id="wab-bar-grad" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stop-color="${theme.emblem2}"/><stop offset="100%" stop-color="${theme.emblem1}"/></linearGradient>`,
    `</defs>`,
    `<g clip-path="url(#wab-clip)">`,
    `<rect x="0" y="0" width="${WIDTH}" height="${totalHeight}" rx="26" fill="${theme.bg}"/>`,
    `<rect x="0" y="0" width="${WIDTH}" height="${totalHeight}" fill="url(#wab-grid)"/>`,
    `<rect x="0" y="0" width="${WIDTH}" height="${totalHeight}" fill="url(#wab-g1)"/>`,
    `<rect x="0" y="0" width="${WIDTH}" height="${totalHeight}" fill="url(#wab-g2)"/>`,
    `</g>`,
    `<rect x="0.5" y="0.5" width="${WIDTH - 1}" height="${totalHeight - 1}" rx="26" fill="none" stroke="${theme.cardBorder}" stroke-width="1"/>`,
    ...parts,
    `</svg>`,
  ].join("");
}
