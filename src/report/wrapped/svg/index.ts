import { t } from "../../../i18n/runtime";
import type { GalleryAspectRatio } from "../../../lib/sharePreference";
import type { WrappedViewModel } from "../../../lib/wrappedCopy";
import { isReportMetricCard } from "../../../lib/wrappedMetricCopy";
import type { ReportCardId } from "../../../types";
import { MABIAO_SITE_URL, WRAPPED_BRAND_LABEL } from "../../posterFrame";
import type { WrappedSkinId } from "../skinRegistry";
import { svgPaletteFor } from "./palette";
import {
  escapeXml,
  estimateTextWidth,
  svgBackdrop,
  svgBrandPromoPill,
  svgDocumentDefs,
  svgSignatureChip,
  svgText,
  truncateText,
} from "./primitives";
import { renderAnnualReviewSection } from "./renderAnnualReview";
import {
  renderAnnualJourneySection,
  renderAnnualMomentsSection,
} from "./renderAnnualHighlights";
import { renderMetricsSection } from "./renderMetrics";
import {
  renderCircadianSection,
  renderCoverCardBody,
  renderLateNightSection,
  renderOverviewCardBody,
  renderPersonaCardBody,
  renderRhythmSection,
  type CardBox,
} from "./renderCoreCards";
import {
  renderDebugStorySection,
  renderHumanMomentsSection,
  renderThemesSection,
  renderVocabularySection,
} from "./renderSemanticCards";

export { svgPaletteFor, type WrappedSvgPalette } from "./palette";
export { renderWrappedLongPosterSvg } from "./renderLongPoster";
export { renderWrappedAnnualCompactSvg } from "./renderAnnualCompact";

const ASPECT_DIMENSIONS: Record<GalleryAspectRatio, { width: number; height: number; padX: number; padY: number }> = {
  "9:16": { width: 540, height: 960, padX: 34, padY: 34 },
  "3:4": { width: 600, height: 800, padX: 30, padY: 28 },
  "1:1": { width: 720, height: 720, padX: 28, padY: 26 },
  "16:9": { width: 960, height: 540, padX: 28, padY: 22 },
};

function renderCardContent(data: WrappedViewModel, cardId: ReportCardId, box: CardBox): string {
  if (isReportMetricCard(cardId)) {
    const card = data.metricCards[cardId];
    if (!card) throw new Error(t("没有可导出的报告数据"));
    return renderMetricsSection(box, card).markup;
  }
  switch (cardId) {
    case "cover":
      return renderCoverCardBody(data, box);
    case "overview":
      return renderOverviewCardBody(data, box);
    case "rhythm": {
      if (!data.rhythm) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderRhythmSection({
        x: box.x,
        y: box.y,
        width: box.width,
        rhythm: data.rhythm,
        palette: box.palette,
        compact: box.compact,
      }).markup;
    }
    case "annual_review": {
      if (!data.annualReview) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderAnnualReviewSection(box, data.annualReview).markup;
    }
    case "annual_moments": {
      if (!data.annualMoments) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderAnnualMomentsSection({
        x: box.x,
        y: box.y,
        width: box.width,
        moments: data.annualMoments,
        palette: box.palette,
        compact: box.compact,
      }).markup;
    }
    case "annual_journey": {
      if (!data.annualJourney) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderAnnualJourneySection({
        x: box.x,
        y: box.y,
        width: box.width,
        journey: data.annualJourney,
        palette: box.palette,
      }).markup;
    }
    case "circadian": {
      if (!data.circadian) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderCircadianSection({
        x: box.x,
        y: box.y,
        width: box.width,
        circadian: data.circadian,
        palette: box.palette,
        compact: box.compact,
      }).markup;
    }
    case "late_night": {
      if (!data.lateNight) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderLateNightSection({
        x: box.x,
        y: box.y,
        width: box.width,
        lateNight: data.lateNight,
        palette: box.palette,
        idPrefix: box.idPrefix,
      }).markup;
    }
    case "vocabulary": {
      if (!data.vocabulary) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderVocabularySection({
        x: box.x,
        y: box.y,
        width: box.width,
        vocabulary: data.vocabulary,
        palette: box.palette,
        compact: box.compact,
      }).markup;
    }
    case "themes": {
      if (!data.themes) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderThemesSection({
        x: box.x,
        y: box.y,
        width: box.width,
        themes: data.themes,
        palette: box.palette,
        compact: box.compact,
      }).markup;
    }
    case "debug_story": {
      if (!data.debugStory) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderDebugStorySection({
        x: box.x,
        y: box.y,
        width: box.width,
        debugStory: data.debugStory,
        palette: box.palette,
      }).markup;
    }
    case "human_moments": {
      if (!data.humanMoments) {
        throw new Error(t("没有可导出的报告数据"));
      }
      return renderHumanMomentsSection({
        x: box.x,
        y: box.y,
        width: box.width,
        humanMoments: data.humanMoments,
        palette: box.palette,
      }).markup;
    }
    case "persona":
      return renderPersonaCardBody(data, box);
    default: {
      const exhausted: never = cardId;
      return exhausted;
    }
  }
}

/** 零 DOM 依赖纯 TypeScript 生成单张已启用 Wrapped 卡片 SVG。 */
export function renderWrappedCardSvg(
  data: WrappedViewModel,
  cardId: ReportCardId,
  skinId: WrappedSkinId,
  aspect: GalleryAspectRatio = "9:16",
): string {
  const stepIdx = data.enabledCards.indexOf(cardId);
  if (stepIdx < 0) {
    throw new Error(t("没有可导出的报告数据"));
  }
  const palette = svgPaletteFor(skinId);
  const dim = ASPECT_DIMENSIONS[aspect];
  const idPrefix = `wc-${cardId.replace(/_/g, "-")}`;
  const stepNum = stepIdx + 1;
  const totalSteps = Math.max(data.enabledCards.length, 1);
  const stepText = `${String(stepNum).padStart(2, "0")} / ${String(totalSteps).padStart(2, "0")}`;
  const footRight =
    cardId === "persona" ? (data.persona.footerTag ?? data.rangeLabel) : data.rangeLabel;

  const headY = dim.padY + 13;
  const bodyY = dim.padY + 38;
  const footY = dim.height - dim.padY + 2;
  const bodyHeight = footY - 26 - bodyY;
  const contentWidth = dim.width - dim.padX * 2;
  const kickerText = `${palette.kickerPrefix}${data.kicker.toUpperCase()}`;
  const stepWidth = Math.ceil(estimateTextWidth(stepText, 12)) + 10;
  const promoPill = svgBrandPromoPill({
    x: dim.width - dim.padX - stepWidth,
    y: headY - 15,
    text: MABIAO_SITE_URL,
    bg: palette.pillBg,
    border: palette.pillBorder,
    fg: palette.accentFg,
    font: palette.fontBody,
    alignRight: true,
  });
  const sigStartX = dim.padX + Math.ceil(estimateTextWidth(kickerText, 12) * 1.12) + 10;
  const sigChip = data.signature
    ? svgSignatureChip({
        x: sigStartX,
        y: headY - 15,
        maxWidth: promoPill.left - sigStartX - 8,
        text: data.signature,
        bg: palette.chipBg,
        border: palette.line,
        fg: palette.fg,
        font: palette.fontBody,
      })
    : null;

  const bodyMarkup = renderCardContent(data, cardId, {
    x: dim.padX,
    y: bodyY,
    width: contentWidth,
    height: bodyHeight,
    palette,
    idPrefix,
    compact: aspect !== "9:16",
  });

  return [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${dim.width} ${dim.height}" width="${dim.width}" height="${dim.height}" data-wrapped-card="${escapeXml(cardId)}" data-wrapped-skin="${escapeXml(palette.id)}" data-wrapped-aspect="${escapeXml(aspect)}">`,
    svgDocumentDefs(palette, dim.width, dim.height, idPrefix),
    `<clipPath id="${idPrefix}-body-clip"><rect x="${dim.padX}" y="${bodyY}" width="${contentWidth}" height="${bodyHeight}"/></clipPath>`,
    svgBackdrop(palette, dim.width, dim.height, idPrefix),
    svgText({
      x: dim.padX,
      y: headY,
      text: kickerText,
      fill: palette.accent,
      size: 12,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1.4,
    }),
    sigChip?.markup ?? "",
    promoPill.markup,
    svgText({
      x: dim.width - dim.padX,
      y: headY,
      text: stepText,
      fill: palette.muted,
      size: 12,
      weight: 600,
      anchor: "end",
      font: palette.fontBody,
      letterSpacing: 0.8,
    }),
    `<g clip-path="url(#${idPrefix}-body-clip)">${bodyMarkup}</g>`,
    `<line x1="${dim.padX}" y1="${footY - 20}" x2="${dim.width - dim.padX}" y2="${footY - 20}" stroke="${palette.line}" stroke-width="1"/>`,
    svgText({
      x: dim.padX,
      y: footY,
      text: WRAPPED_BRAND_LABEL,
      fill: palette.muted,
      size: 11,
      weight: 700,
      font: palette.fontBody,
      letterSpacing: 1.2,
    }),
    svgText({
      x: dim.width - dim.padX,
      y: footY,
      text: truncateText(footRight, contentWidth - 100, 11),
      fill: palette.muted,
      size: 11,
      anchor: "end",
      font: palette.fontBody,
    }),
    `</svg>`,
  ].join("");
}
