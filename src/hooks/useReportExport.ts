import { useRef, useState } from "react";
import { flushSync } from "react-dom";
import { t } from "../i18n/runtime";
import { humanStatus } from "../lib/format";
import type { GalleryAspectRatio, SharePreference } from "../lib/sharePreference";
import type { WrappedAnnualCompactViewModel } from "../lib/wrappedAnnualCompact";
import type { WrappedViewModel } from "../lib/wrappedCopy";
import type { ReportCardId, ReportDto } from "../types";
import type { GalleryCardAction } from "../components/ReportCardGallery";
import { exportImage, exportReportPngBatch, exportSvg } from "../lib/exportFile";
import { copyReportImage } from "../lib/copyReportImage";
import { buildReportShareCaption } from "../lib/reportShareCaption";
import { capturePoster } from "../report/capturePoster";
import { resolveWrappedSkin } from "../report/wrapped/skinRegistry";
type CopyStatus = { tone: "ok" | "error"; text: string };

type ShareTarget =
  | { kind: "classic" }
  | { kind: "long" }
  | { kind: "compact" }
  | { kind: "story_card"; cardId?: ReportCardId }
  | { kind: "gallery_card"; cardId: ReportCardId };

function exportFilenameFor(suffix: string, target: ShareTarget): string {
  switch (target.kind) {
    case "story_card":
      return target.cardId
        ? t("码表报告-{v0}-{v1}.png", { v0: suffix, v1: target.cardId })
        : t("码表报告-{v0}.png", { v0: suffix });
    case "gallery_card":
      return t("码表报告-{v0}-{v1}.png", { v0: suffix, v1: target.cardId });
    case "long":
      return t("码表报告-{v0}-长图.png", { v0: suffix });
    case "compact":
      return t("码表报告-{v0}-简版.png", { v0: suffix });
    case "classic":
      return t("码表报告-{v0}.png", { v0: suffix });
  }
}

function exportSvgFilenameFor(
  suffix: string,
  target: Exclude<ShareTarget, { kind: "classic" }>,
): string {
  switch (target.kind) {
    case "story_card":
      return target.cardId
        ? t("码表报告-{v0}-{v1}.svg", { v0: suffix, v1: target.cardId })
        : t("码表报告-{v0}.svg", { v0: suffix });
    case "gallery_card":
      return t("码表报告-{v0}-{v1}.svg", { v0: suffix, v1: target.cardId });
    case "long":
      return t("码表报告-{v0}-长图.svg", { v0: suffix });
    case "compact":
      return t("码表报告-{v0}-简版.svg", { v0: suffix });
  }
}

function captureBackdropColor(
  preference: SharePreference,
  target: ShareTarget,
): string | null {
  if (!preference.pngBackdrop) {
    return null;
  }
  if (target.kind === "classic") {
    return preference.posterStyleId === "dark-analytics" ? "#090d18" : "#ece6dc";
  }
  return resolveWrappedSkin(preference.wrappedSkinId).frameBackdrop;
}

export function useReportExport(
  reportDto: ReportDto | null,
  wrappedData: WrappedViewModel | null,
  annualCompactData: WrappedAnnualCompactViewModel | null,
  preference: SharePreference,
  storyIndex: number,
  selected: ReportCardId[],
) {
  const isStoryMode = preference.viewMode === "story";
  const isLongMode = preference.viewMode === "long";
  const isCompactMode = preference.viewMode === "compact";
  const posterRef = useRef<HTMLElement>(null);
  const storyCardRef = useRef<HTMLElement>(null);
  const longPosterRef = useRef<HTMLElement>(null);
  const compactPosterRef = useRef<HTMLElement>(null);
  const galleryCardNodesRef = useRef(new Map<ReportCardId, HTMLElement>());
  const copyRun = useRef(0);
  const copyingRef = useRef(false);
  const [imageAction, setImageAction] = useState<"copy" | "save" | "svg" | "batch" | null>(null);
  const [batchProgress, setBatchProgress] = useState<{
    done: number;
    total: number;
    phase: "capturing" | "writing";
  } | null>(null);
  const [galleryAction, setGalleryAction] = useState<GalleryCardAction>(null);
  const copying = imageAction !== null;
  const [copyStatus, setCopyStatus] = useState<CopyStatus | null>(null);

  async function captureAndDeliverImage(
    node: HTMLElement | null,
    target: ShareTarget,
    save: boolean,
  ) {
    if (!node) {
      setCopyStatus({ tone: "error", text: t("找不到海报节点") });
      return;
    }
    if (copyingRef.current) {
      return;
    }
    copyingRef.current = true;
    const run = ++copyRun.current;
    const actionKind = save ? "save" : "copy";
    // 在调用光栅化之前同步刷新静态导出态，确保移除热力图切换按钮、展开三幕剧并清除词云选中态。
    flushSync(() => {
      setImageAction(actionKind);
      setGalleryAction(
        target.kind === "gallery_card" ? { cardId: target.cardId, action: actionKind } : null,
      );
      setCopyStatus(null);
    });
    try {
      const backdropColor = captureBackdropColor(preference, target);
      const dataUrl = backdropColor
        ? await capturePoster(node, { backdropColor })
        : await capturePoster(node);
      if (run !== copyRun.current) {
        return;
      }
      if (save) {
        const filename = exportFilenameFor(periodFilenameSuffix(), target);
        if ((await exportImage(filename, dataUrl)) && run === copyRun.current) {
          setCopyStatus({ tone: "ok", text: t("已保存 PNG") });
        }
        return;
      }
      await copyReportImage(dataUrl);
      if (run !== copyRun.current) {
        return;
      }
      setCopyStatus({ tone: "ok", text: t("已复制，可以去聊天窗口粘贴了") });
    } catch (caught: unknown) {
      if (run !== copyRun.current) {
        return;
      }
      setCopyStatus({ tone: "error", text: humanStatus(caught) });
    } finally {
      if (run === copyRun.current) {
        copyingRef.current = false;
        setImageAction(null);
        setGalleryAction(null);
      }
    }
  }

  async function shareActiveImage(save = false) {
    if (isStoryMode) {
      const activeCardId = wrappedData
        ? (wrappedData.enabledCards[
            Math.min(storyIndex, Math.max(wrappedData.enabledCards.length - 1, 0))
          ] ?? undefined)
        : undefined;
      await captureAndDeliverImage(
        storyCardRef.current,
        { kind: "story_card", cardId: activeCardId },
        save,
      );
      return;
    }
    if (isLongMode) {
      await captureAndDeliverImage(longPosterRef.current, { kind: "long" }, save);
      return;
    }
    if (isCompactMode) {
      await captureAndDeliverImage(compactPosterRef.current, { kind: "compact" }, save);
      return;
    }
    await captureAndDeliverImage(posterRef.current, { kind: "classic" }, save);
  }

  function shareGalleryCard(cardId: ReportCardId, node: HTMLElement | null, save: boolean) {
    void captureAndDeliverImage(node, { kind: "gallery_card", cardId }, save);
  }

  function periodFilenameSuffix(): string {
    return reportDto?.period_kind === "year"
      ? reportDto.start_date.slice(0, 4)
      : (reportDto?.start_date ?? "report");
  }

  async function deliverVectorSvg(
    target: Exclude<ShareTarget, { kind: "classic" }>,
    aspect: GalleryAspectRatio = "9:16",
  ) {
    if (!wrappedData) {
      setCopyStatus({ tone: "error", text: t("没有可导出的报告数据") });
      return;
    }
    if (copyingRef.current) {
      return;
    }
    copyingRef.current = true;
    const run = ++copyRun.current;
    setImageAction("svg");
    setGalleryAction(
      target.kind === "gallery_card" ? { cardId: target.cardId, action: "svg" } : null,
    );
    setCopyStatus(null);
    try {
      const {
        renderWrappedAnnualCompactSvg,
        renderWrappedCardSvg,
        renderWrappedLongPosterSvg,
      } = await import("../report/wrapped/svg");
      let svg: string;
      if (target.kind === "compact") {
        if (!annualCompactData) {
          throw new Error(t("没有可导出的报告数据"));
        }
        svg = renderWrappedAnnualCompactSvg(annualCompactData, preference.wrappedSkinId);
      } else if (target.kind === "long") {
        svg = renderWrappedLongPosterSvg(wrappedData, preference.wrappedSkinId);
      } else {
        const cardId = target.cardId;
        if (!cardId) {
          throw new Error(t("没有可导出的报告数据"));
        }
        svg = renderWrappedCardSvg(wrappedData, cardId, preference.wrappedSkinId, aspect);
      }
      const filename = exportSvgFilenameFor(periodFilenameSuffix(), target);
      if ((await exportSvg(filename, svg)) && run === copyRun.current) {
        setCopyStatus({ tone: "ok", text: t("已保存 SVG") });
      }
    } catch (caught: unknown) {
      if (run !== copyRun.current) {
        return;
      }
      setCopyStatus({ tone: "error", text: humanStatus(caught) });
    } finally {
      if (run === copyRun.current) {
        copyingRef.current = false;
        setImageAction(null);
        setGalleryAction(null);
      }
    }
  }

  async function exportActiveSvg() {
    if (isCompactMode) {
      await deliverVectorSvg({ kind: "compact" });
      return;
    }
    if (isLongMode) {
      await deliverVectorSvg({ kind: "long" });
      return;
    }
    if (isStoryMode && wrappedData) {
      const activeCardId =
        wrappedData.enabledCards[
          Math.min(storyIndex, Math.max(wrappedData.enabledCards.length - 1, 0))
        ];
      await deliverVectorSvg({ kind: "story_card", cardId: activeCardId }, "9:16");
    }
  }

  function exportGalleryCardSvg(cardId: ReportCardId) {
    void deliverVectorSvg({ kind: "gallery_card", cardId }, preference.galleryAspect);
  }

  async function batchExportGalleryPngs() {
    if (!wrappedData || selected.length === 0 || copyingRef.current) {
      return;
    }
    copyingRef.current = true;
    const run = ++copyRun.current;
    const cards = selected;
    flushSync(() => {
      setImageAction("batch");
      setGalleryAction(null);
      setBatchProgress({ done: 0, total: cards.length, phase: "capturing" });
      setCopyStatus(null);
    });
    try {
      const files: { filename: string; dataUrl: string }[] = [];
      for (let index = 0; index < cards.length; index += 1) {
        const cardId = cards[index];
        if (!cardId) {
          continue;
        }
        setBatchProgress({ done: index + 1, total: cards.length, phase: "capturing" });
        const node = galleryCardNodesRef.current.get(cardId);
        if (!node) {
          throw new Error(t("找不到待导出的卡片节点"));
        }
        const backdropColor = captureBackdropColor(preference, { kind: "gallery_card", cardId });
        const dataUrl = backdropColor
          ? await capturePoster(node, { backdropColor })
          : await capturePoster(node);
        if (run !== copyRun.current) {
          return;
        }
        files.push({
          filename: `${String(index + 1).padStart(2, "0")}-${cardId}.png`,
          dataUrl,
        });
      }
      setBatchProgress({ done: cards.length, total: cards.length, phase: "writing" });
      const result = await exportReportPngBatch(periodFilenameSuffix(), files);
      if (result && run === copyRun.current) {
        setCopyStatus({
          tone: "ok",
          text: t("已导出 {count} 张卡片 PNG 至 {dir}", {
            count: result.file_count,
            dir: result.directory,
          }),
        });
      }
    } catch (caught: unknown) {
      if (run !== copyRun.current) {
        return;
      }
      setCopyStatus({ tone: "error", text: humanStatus(caught) });
    } finally {
      if (run === copyRun.current) {
        copyingRef.current = false;
        setImageAction(null);
        setBatchProgress(null);
      }
    }
  }

  const batchButtonLabel =
    imageAction === "batch" && batchProgress
      ? batchProgress.phase === "writing"
        ? t("正在写入导出目录…")
        : t("正在导出卡片 ({done}/{total})…", {
            done: batchProgress.done,
            total: batchProgress.total,
          })
      : !wrappedData || selected.length === wrappedData.enabledCards.length
        ? t("批量导出全部卡片 (PNG)")
        : t("导出已选 {n} 张 (PNG)", { n: selected.length });

  const copyButtonLabel =
    imageAction === "copy"
      ? t("正在复制…")
      : isStoryMode
        ? t("复制当前卡")
        : isLongMode
          ? t("复制长图")
          : isCompactMode
            ? t("复制简版")
            : t("复制图片");

  async function copyShareCaption(statsOnly = false) {
    if (!reportDto?.has_data || copyingRef.current) {
      return;
    }
    const caption = buildReportShareCaption(reportDto, wrappedData, {
      privacyMask: preference.privacyMask,
      hideCost: preference.hideCost,
      statsOnly,
      signature: preference.signature,
    });
    if (!caption) {
      setCopyStatus({ tone: "error", text: t("没有可导出的报告数据") });
      return;
    }
    try {
      await navigator.clipboard.writeText(caption);
      setCopyStatus({ tone: "ok", text: t("已复制配文，可直接粘贴分享") });
    } catch (caught: unknown) {
      setCopyStatus({ tone: "error", text: humanStatus(caught) });
    }
  }

  return {
    posterRef,
    storyCardRef,
    longPosterRef,
    compactPosterRef,
    galleryCardNodesRef,
    copyingRef,
    imageAction,
    copying,
    galleryAction,
    copyStatus,
    setCopyStatus,
    batchExportGalleryPngs,
    batchButtonLabel,
    shareActiveImage,
    copyButtonLabel,
    exportActiveSvg,
    shareGalleryCard,
    exportGalleryCardSvg,
    copyShareCaption,
  };
}
