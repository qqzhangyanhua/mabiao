import { t } from "../../../i18n/runtime";
import type { WrappedViewModel } from "../../../lib/wrappedCopy";
import { REPORT_METRIC_CARDS } from "../../../lib/wrappedMetricCopy";
import { MABIAO_SITE_URL, WRAPPED_BRAND_LABEL } from "../../posterFrame";
import type { WrappedSkinId } from "../skinRegistry";
import { svgPaletteFor } from "./palette";
import { renderAnnualReviewSection } from "./renderAnnualReview";
import {
  renderAnnualJourneySection,
  renderAnnualMomentsSection,
} from "./renderAnnualHighlights";
import { renderMetricsSection } from "./renderMetrics";
import {
  escapeXml,
  estimateTextWidth,
  renderKpiRow,
  renderShareBarPanel,
  svgBackdrop,
  svgBrandPromoPill,
  svgDocumentDefs,
  svgPill,
  svgSignatureChip,
  svgText,
  svgWrappedText,
  truncateText,
  wrapText,
} from "./primitives";
import {
  renderCircadianSection,
  renderCursorAccountBlock,
  renderHeroBlock,
  renderLateNightSection,
  renderModelsPanel,
  renderPersonaBannerAndTraits,
  renderProjectsPanel,
  renderRhythmSection,
} from "./renderCoreCards";
import {
  renderDebugStorySection,
  renderHumanMomentsSection,
  renderThemesSection,
  renderVocabularySection,
} from "./renderSemanticCards";

const LONG_WIDTH = 640;
const PAD_X = 34;
const CONTENT_W = LONG_WIDTH - PAD_X * 2;
const SECTION_GAP = 24;

function sectionDivider(y: number, stroke: string): string {
  return `<line x1="${PAD_X}" y1="${y}" x2="${LONG_WIDTH - PAD_X}" y2="${y}" stroke="${stroke}" stroke-width="1"/>`;
}

/** 零 DOM 依赖纯 TypeScript 生成 Wrapped 浓缩长图 SVG（自动承接皮肤色板、双语、隐私打码与可选 Stage 3 叙事）。 */
export function renderWrappedLongPosterSvg(
  data: WrappedViewModel,
  skinId: WrappedSkinId,
): string {
  const palette = svgPaletteFor(skinId);
  const enabled = new Set(data.enabledCards);
  const idPrefix = "wlp";
  const parts: string[] = [];
  let y = 34;

  // 1. 封面与进行中标注（页头：周期标记 + 可选个人署名 + 推广网址徽章）
  const kickerText = `${palette.kickerPrefix}${data.kicker.toUpperCase()}`;
  const promoPill = svgBrandPromoPill({
    x: LONG_WIDTH - PAD_X,
    y: y - 2,
    text: MABIAO_SITE_URL,
    bg: palette.pillBg,
    border: palette.pillBorder,
    fg: palette.accentFg,
    font: palette.fontBody,
    alignRight: true,
  });
  const sigStartX = PAD_X + Math.ceil(estimateTextWidth(kickerText, 12) * 1.12) + 10;
  const sigChip = data.signature
    ? svgSignatureChip({
        x: sigStartX,
        y: y - 2,
        maxWidth: promoPill.left - sigStartX - 8,
        text: data.signature,
        bg: palette.chipBg,
        border: palette.line,
        fg: palette.fg,
        font: palette.fontBody,
      })
    : null;
  parts.push(
    svgText({
      x: PAD_X,
      y: y + 13,
      text: kickerText,
      fill: palette.accent,
      size: 12,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1.4,
    }),
    sigChip?.markup ?? "",
    promoPill.markup,
  );
  y += 32;

  const titleLines = wrapText(data.cover.title, CONTENT_W, 34, 2);
  parts.push(
    svgWrappedText({
      x: PAD_X,
      y: y + 34,
      lines: titleLines,
      lineHeight: 40,
      fill: palette.fg,
      size: 34,
      weight: 800,
      font: palette.fontDisplay,
    }),
  );
  y += titleLines.length * 40 + 10;

  parts.push(
    svgText({
      x: PAD_X,
      y: y + 14,
      text: data.rangeLabel,
      fill: palette.muted,
      size: 14,
      weight: 600,
      font: palette.fontBody,
    }),
  );
  if (data.inProgressLabel) {
    const pill = svgPill({
      x: PAD_X + Math.min(estimateTextWidth(data.rangeLabel, 14) + 12, CONTENT_W - 200),
      y: y - 2,
      text: data.inProgressLabel,
      palette,
    });
    parts.push(pill.markup);
  }
  y += 28;

  parts.push(
    svgText({
      x: PAD_X,
      y: y + 14,
      text: truncateText(data.cover.subtitle, CONTENT_W, 14),
      fill: palette.soft,
      size: 14,
      font: palette.fontBody,
    }),
  );
  y += 28;

  const hero = renderHeroBlock({
    x: PAD_X,
    y,
    width: CONTENT_W,
    tokensLabel: data.overview.totalTokensLabel,
    unit: data.overview.totalUnit,
    costLabel: data.overview.totalCostLabel,
    analogyLabel: data.cover.analogyLabel,
    palette,
  });
  parts.push(hero.markup);
  y += hero.height + SECTION_GAP;

  // 2. 编程人格、五维风格光谱与最多 3 条特质（含可选 Stage 3 收官金句）
  if (enabled.has("persona")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const personaBlock = renderPersonaBannerAndTraits({
      x: PAD_X,
      y,
      width: CONTENT_W,
      persona: data.persona,
      palette,
      idPrefix,
      maxTraits: 3,
      includeSpectrum: true,
    });
    parts.push(personaBlock.markup);
    y += personaBlock.height + SECTION_GAP;
  }

  // 3. 核心指标、来源占比、主力模型与高频项目
  if (enabled.has("overview")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    parts.push(
      svgText({
        x: PAD_X,
        y: y + 12,
        text: t("核心指标"),
        fill: palette.muted,
        size: 11,
        weight: 700,
        font: palette.fontBody,
        letterSpacing: 1,
      }),
    );
    y += 22;

    const longKpis = renderKpiRow({
      x: PAD_X,
      y,
      width: CONTENT_W,
      kpis: data.overview.longKpis,
      palette,
      compact: true,
    });
    parts.push(longKpis.markup);
    y += longKpis.height + 12;

    if (data.overview.sources.length > 0) {
      const share = renderShareBarPanel({
        x: PAD_X,
        y,
        width: CONTENT_W,
        title: t("来源占比"),
        sources: data.overview.sources,
        palette,
      });
      parts.push(share.markup);
      y += share.height + 12;
    }

    if (data.overview.models.length > 0) {
      const models = renderModelsPanel({
        x: PAD_X,
        y,
        width: CONTENT_W,
        models: data.overview.models,
        palette,
      });
      parts.push(models.markup);
      y += models.height + 12;
    }

    if (data.overview.projects.length > 0) {
      const projects = renderProjectsPanel({
        x: PAD_X,
        y,
        width: CONTENT_W,
        projects: data.overview.projects,
        palette,
      });
      parts.push(projects.markup);
      y += projects.height + 12;
    }
    y += SECTION_GAP - 12;
  }

  // 4. 节奏 / 热力图
  if (data.rhythm && enabled.has("rhythm")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const rhythmBlock = renderRhythmSection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      rhythm: data.rhythm,
      palette,
      compact: true,
    });
    parts.push(rhythmBlock.markup);
    y += rhythmBlock.height + SECTION_GAP;
  }

  if (data.annualReview && enabled.has("annual_review")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const block = renderAnnualReviewSection(
      { x: PAD_X, y, width: CONTENT_W, palette },
      data.annualReview,
    );
    parts.push(block.markup);
    y += block.height + SECTION_GAP;
  }

  if (data.annualMoments && enabled.has("annual_moments")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const momentsBlock = renderAnnualMomentsSection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      moments: data.annualMoments,
      palette,
    });
    parts.push(momentsBlock.markup);
    y += momentsBlock.height + SECTION_GAP;
  }

  if (data.annualJourney && enabled.has("annual_journey")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const journeyBlock = renderAnnualJourneySection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      journey: data.annualJourney,
      palette,
    });
    parts.push(journeyBlock.markup);
    y += journeyBlock.height + SECTION_GAP;
  }

  // 5. 24 小时生物钟
  if (data.circadian && enabled.has("circadian")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const circadianBlock = renderCircadianSection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      circadian: data.circadian,
      palette,
      compact: true,
    });
    parts.push(circadianBlock.markup);
    y += circadianBlock.height + SECTION_GAP;
  }

  // 6. 深夜最晚时刻
  if (data.lateNight && enabled.has("late_night")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const lateBlock = renderLateNightSection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      lateNight: data.lateNight,
      palette,
      idPrefix,
    });
    parts.push(lateBlock.markup);
    y += lateBlock.height + SECTION_GAP;
  }

  for (const id of REPORT_METRIC_CARDS) {
    const card = enabled.has(id) ? data.metricCards[id] : undefined;
    if (!card) continue;
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const block = renderMetricsSection({ x: PAD_X, y, width: CONTENT_W, palette }, card);
    parts.push(block.markup);
    y += block.height + SECTION_GAP;
  }

  // 7. 对话语义：高频词
  if (data.vocabulary && enabled.has("vocabulary")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const vocabBlock = renderVocabularySection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      vocabulary: data.vocabulary,
      palette,
      compact: true,
    });
    parts.push(vocabBlock.markup);
    y += vocabBlock.height + SECTION_GAP;
  }

  // 8. 对话语义：探索方向、排障三幕剧、有趣人类发言录
  if (data.themes && enabled.has("themes")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const themesBlock = renderThemesSection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      themes: data.themes,
      palette,
      compact: true,
    });
    parts.push(themesBlock.markup);
    y += themesBlock.height + SECTION_GAP;
  }

  if (data.debugStory && enabled.has("debug_story")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const debugBlock = renderDebugStorySection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      debugStory: data.debugStory,
      palette,
    });
    parts.push(debugBlock.markup);
    y += debugBlock.height + SECTION_GAP;
  }

  if (data.humanMoments && enabled.has("human_moments")) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const momentsBlock = renderHumanMomentsSection({
      x: PAD_X,
      y,
      width: CONTENT_W,
      humanMoments: data.humanMoments,
      palette,
      longPoster: true,
    });
    parts.push(momentsBlock.markup);
    y += momentsBlock.height + SECTION_GAP;
  }

  // 9. 独立 Cursor 账号用量分区
  if (enabled.has("overview") && data.overview.cursorAccount) {
    parts.push(sectionDivider(y - SECTION_GAP / 2, palette.line));
    const cursor = renderCursorAccountBlock({
      x: PAD_X,
      y,
      width: CONTENT_W,
      cursor: data.overview.cursorAccount,
      palette,
    });
    parts.push(cursor.markup);
    y += cursor.height + SECTION_GAP;
  }

  // 10. 页脚
  const footRight = enabled.has("persona")
    ? (data.persona.footerTag ?? data.rangeLabel)
    : data.rangeLabel;
  parts.push(
    sectionDivider(y - 8, palette.line),
    svgText({
      x: PAD_X,
      y: y + 14,
      text: WRAPPED_BRAND_LABEL,
      fill: palette.muted,
      size: 11,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1.2,
    }),
    svgText({
      x: LONG_WIDTH - PAD_X,
      y: y + 14,
      text: truncateText(footRight, CONTENT_W - 100, 11),
      fill: palette.muted,
      size: 11,
      anchor: "end",
      font: palette.fontBody,
    }),
  );
  const totalHeight = y + 40;

  return [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${LONG_WIDTH} ${totalHeight}" width="${LONG_WIDTH}" height="${totalHeight}" data-wrapped-long-poster="true" data-wrapped-skin="${escapeXml(palette.id)}">`,
    svgDocumentDefs(palette, LONG_WIDTH, totalHeight, idPrefix),
    svgBackdrop(palette, LONG_WIDTH, totalHeight, idPrefix),
    ...parts,
    `</svg>`,
  ].join("");
}
