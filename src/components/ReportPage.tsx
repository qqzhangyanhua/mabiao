import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../icons";
import { exportImage, exportReportPngBatch, exportSvg } from "../lib/exportFile";
import { copyReportImage } from "../lib/copyReportImage";
import { humanStatus } from "../lib/format";
import {
  inProgressAnnotation,
  periodRangeLabel,
  periodStatusCopy,
  toPosterViewModel,
} from "../lib/reportCopy";
import {
  clampCustomRange,
  lastCompletedWeekEnd,
  periodEndFromOffset,
  periodStartFromOffset,
  reportPeriodPayload,
  weekStartFromOffset,
} from "../lib/reportPeriod";
import {
  loadSharePreference,
  saveSharePreference,
  type GalleryAspectRatio,
  type ReportViewMode,
  type SharePreference,
} from "../lib/sharePreference";
import { semanticCoverageHint, toWrappedViewModel } from "../lib/wrappedCopy";
import { capturePoster } from "../report/capturePoster";
import { ReportPoster } from "../report/ReportPoster";
import type { ReportPosterStyleId } from "../report/posterStyleRegistry";
import type { WrappedSkinId } from "../report/wrapped/skinRegistry";
import { renderWrappedCardSvg, renderWrappedLongPosterSvg } from "../report/wrapped/svg";
import { WrappedLongPoster } from "../report/wrapped/WrappedLongPoster";
import type {
  ReportCardId,
  ReportDto,
  ReportNarrativeDto,
  ReportPeriodKind,
  ReportSemanticDto,
  ReportSemanticProgressDto,
} from "../types";
import { EmptyState } from "./EmptyState";
import { ReportCardGallery, type GalleryCardAction } from "./ReportCardGallery";
import { ReportNarrativePanel } from "./ReportNarrativePanel";
import { ReportPeriodControls, type ReportPeriodQuery } from "./ReportPeriodControls";
import { ReportPreviewFrame } from "./ReportPreviewFrame";
import { ReportStoryDeck } from "./ReportStoryDeck";
import { SharePosterStyles } from "./SharePosterStyles";
import { Spinner } from "./Spinner";
import { WrappedSkinPicker } from "./WrappedSkinPicker";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { t, useI18n } from "../i18n/index";
import { workNotesDtoForLanguage } from "../lib/workNotesPreference";

type CopyStatus = { tone: "ok" | "error"; text: string };

const VIEW_MODE_OPTIONS: { value: ReportViewMode; label: string }[] = [
  { value: "story", label: "故事流" },
  { value: "gallery", label: "卡片墙" },
  { value: "long", label: "浓缩长图" },
  { value: "classic", label: "经典海报" },
];

type ShareTarget =
  | { kind: "classic" }
  | { kind: "long" }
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
  }
}

export function ReportPage() {
  const { locale } = useI18n();
  const posterRef = useRef<HTMLElement>(null);
  const storyCardRef = useRef<HTMLElement>(null);
  const longPosterRef = useRef<HTMLElement>(null);
  const galleryCardNodesRef = useRef(new Map<ReportCardId, HTMLElement>());
  const copyRun = useRef(0);
  const copyingRef = useRef(false);
  const [preference, setPreference] = useState<SharePreference>(loadSharePreference);
  const [storyIndex, setStoryIndex] = useState(0);
  const [query, setQuery] = useState<ReportPeriodQuery>(() => ({
    kind: "week",
    offset: 0,
    includeCurrent: false,
    customFrom: weekStartFromOffset(0),
    customTo: lastCompletedWeekEnd(),
  }));
  const [loadedReport, setLoadedReport] = useState<{
    query: ReportPeriodQuery;
    dto: ReportDto;
  } | null>(null);
  const reportDto = loadedReport?.dto ?? null;
  const [reportError, setReportError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [semanticProgress, setSemanticProgress] = useState<ReportSemanticProgressDto | null>(null);
  const [semanticDto, setSemanticDto] = useState<ReportSemanticDto | null>(null);
  const [narrativeDto, setNarrativeDto] = useState<ReportNarrativeDto | null>(null);
  const [narrativeEnabled, setNarrativeEnabled] = useState(false);
  const [imageAction, setImageAction] = useState<"copy" | "save" | "svg" | "batch" | null>(null);
  const [batchProgress, setBatchProgress] = useState<{
    done: number;
    total: number;
    phase: "capturing" | "writing";
  } | null>(null);
  const [galleryAction, setGalleryAction] = useState<GalleryCardAction>(null);
  const copying = imageAction !== null;
  const [copyStatus, setCopyStatus] = useState<CopyStatus | null>(null);

  useEffect(() => {
    let cancelled = false;
    copyRun.current += 1;
    copyingRef.current = false;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- 切周期时先置 loading 并重置故事流页码，避免沿用上一周期海报
    setLoading(true);
    setReportError(null);
    setSemanticProgress(null);
    setSemanticDto(null);
    setNarrativeDto(null);
    setNarrativeEnabled(false);
    setImageAction(null);
    setBatchProgress(null);
    setGalleryAction(null);
    setCopyStatus(null);
    setStoryIndex(0);
    void invoke<ReportDto>("get_report", {
      period: reportPeriodPayload(
        query.kind,
        query.offset,
        query.customFrom,
        query.customTo,
        query.includeCurrent,
      ),
    })
      .then((next) => {
        if (!cancelled) {
          setLoadedReport({ query, dto: next });
        }
      })
      .catch((caught: unknown) => {
        if (!cancelled) {
          setReportError(humanStatus(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [query]);

  // Stage 2 独立异步对话语义分析：仅在当前周期的 Stage 1 返回有数据后后台启动与轮询，绝不阻塞 Stage 1 首屏秒开。
  useEffect(() => {
    if (loading || reportError || !loadedReport || loadedReport.query !== query || !loadedReport.dto.has_data) {
      return;
    }
    let cancelled = false;
    let inFlight = false;
    let pollTimer: number | null = null;
    const period = reportPeriodPayload(
      query.kind,
      query.offset,
      query.customFrom,
      query.customTo,
      query.includeCurrent,
    );

    const schedulePoll = (expectedRunId: number) => {
      if (cancelled) {
        return;
      }
      pollTimer = window.setTimeout(() => {
        void invoke<ReportSemanticProgressDto>("get_report_semantic_progress")
          .then((progress) => {
            if (cancelled || progress.run_id !== expectedRunId) {
              return;
            }
            setSemanticProgress(progress);
            if (progress.status === "done" && progress.result) {
              inFlight = false;
              setSemanticDto(progress.result);
              return;
            }
            if (progress.status === "running") {
              schedulePoll(expectedRunId);
            } else {
              inFlight = false;
            }
          })
          .catch(() => {
            inFlight = false;
            // Stage 2 轮询异常静默降级，不干扰 Stage 1 报告浏览。
          });
      }, 220);
    };

    void invoke<ReportSemanticProgressDto>("start_report_semantic", { period })
      .then((initial) => {
        if (cancelled) {
          return;
        }
        setSemanticProgress(initial);
        if (initial.status === "done" && initial.result) {
          inFlight = false;
          setSemanticDto(initial.result);
          return;
        }
        if (initial.status === "running") {
          inFlight = true;
          schedulePoll(initial.run_id);
        }
      })
      .catch(() => {
        inFlight = false;
        // Stage 2 启动失败不阻塞 Stage 1。
      });

    return () => {
      cancelled = true;
      if (pollTimer !== null) {
        window.clearTimeout(pollTimer);
      }
      if (inFlight) {
        void invoke("cancel_report_semantic").catch(() => undefined);
      }
    };
  }, [loadedReport, loading, query, reportError]);

  const syncedDto = reportDto && reportDto.period_kind === query.kind ? reportDto : null;
  const effectiveOffset = syncedDto ? syncedDto.offset : query.offset;
  const effectiveIncludeCurrent = syncedDto ? syncedDto.is_in_progress : query.includeCurrent;
  const yearYtdFellBack =
    !loading &&
    !reportError &&
    query.kind === "year" &&
    query.includeCurrent &&
    syncedDto != null &&
    !syncedDto.is_in_progress &&
    syncedDto.has_data;

  const rangeLabel = reportDto
    ? periodRangeLabel(reportDto.start_date, reportDto.end_date)
    : t("正在解析周期…");
  const periodStatus = periodStatusCopy(query.kind);
  const viewOptions = { privacyMask: preference.privacyMask };
  const localeMatchedNarrative = workNotesDtoForLanguage(narrativeDto, locale);
  const activeNarrative = narrativeEnabled ? localeMatchedNarrative : null;
  const posterData = reportDto && !loading ? toPosterViewModel(reportDto, viewOptions) : null;
  const wrappedData =
    reportDto && !loading
      ? toWrappedViewModel(reportDto, viewOptions, semanticDto, activeNarrative)
      : null;
  const narrativePeriod = useMemo(
    () =>
      reportPeriodPayload(
        query.kind,
        query.offset,
        query.customFrom,
        query.customTo,
        query.includeCurrent,
      ),
    [query.kind, query.offset, query.customFrom, query.customTo, query.includeCurrent],
  );
  const currentPeriodKey = reportDto
    ? `${reportDto.period_kind}:${reportDto.start_date}:${reportDto.end_date}`
    : `${query.kind}:${query.offset}:${query.includeCurrent ? "cur" : "done"}:${query.customFrom}:${query.customTo}`;
  const semanticRunning =
    !loading && !reportError && Boolean(reportDto?.has_data) && semanticProgress?.status === "running";
  const semanticHint =
    !loading && !reportError && Boolean(reportDto?.has_data)
      ? semanticCoverageHint(semanticDto)
      : null;
  const isStoryMode = preference.viewMode === "story";
  const isGalleryMode = preference.viewMode === "gallery";
  const isLongMode = preference.viewMode === "long";
  const usesWrappedSkin = preference.viewMode !== "classic";
  const canCopy =
    !copying &&
    !reportError &&
    (isStoryMode || isLongMode ? Boolean(wrappedData) : Boolean(posterData));
  const canBatchExport =
    !loading &&
    !copying &&
    !reportError &&
    Boolean(wrappedData && wrappedData.enabledCards.length > 0);

  function updatePreference(patch: Partial<SharePreference>) {
    if (copyingRef.current) {
      return;
    }
    setPreference((prev) => {
      const next = { ...prev, ...patch };
      saveSharePreference(next);
      return next;
    });
    setCopyStatus(null);
  }

  function updateQuery(updater: (prev: ReportPeriodQuery) => ReportPeriodQuery) {
    if (copyingRef.current) {
      return;
    }
    setQuery(updater);
  }

  function selectPosterStyle(nextStyleId: ReportPosterStyleId) {
    updatePreference({ posterStyleId: nextStyleId });
  }

  function selectWrappedSkin(nextSkinId: WrappedSkinId) {
    updatePreference({ wrappedSkinId: nextSkinId });
  }

  function selectGalleryAspect(nextAspect: GalleryAspectRatio) {
    updatePreference({ galleryAspect: nextAspect });
  }

  function handleKindChange(next: ReportPeriodKind) {
    if (next === "custom") {
      const seedKind = query.kind === "custom" ? "week" : query.kind;
      const nextRange = clampCustomRange(
        reportDto?.start_date ??
          periodStartFromOffset(seedKind, effectiveOffset, new Date(), effectiveIncludeCurrent),
        reportDto?.end_date ??
          periodEndFromOffset(seedKind, effectiveOffset, new Date(), effectiveIncludeCurrent),
      );
      updateQuery((prev) => ({
        ...prev,
        kind: "custom",
        offset: 0,
        includeCurrent: false,
        customFrom: nextRange.from,
        customTo: nextRange.to,
      }));
      return;
    }
    updateQuery((prev) => ({
      ...prev,
      kind: next,
      offset: 0,
      includeCurrent: next === "year",
    }));
  }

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
    setImageAction(actionKind);
    setGalleryAction(
      target.kind === "gallery_card" ? { cardId: target.cardId, action: actionKind } : null,
    );
    setCopyStatus(null);
    try {
      const dataUrl = await capturePoster(node);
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
      await captureAndDeliverImage(storyCardRef.current, { kind: "story_card", cardId: activeCardId }, save);
      return;
    }
    if (isLongMode) {
      await captureAndDeliverImage(longPosterRef.current, { kind: "long" }, save);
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
    setGalleryAction(target.kind === "gallery_card" ? { cardId: target.cardId, action: "svg" } : null);
    setCopyStatus(null);
    try {
      let svg: string;
      if (target.kind === "long") {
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
    if (!wrappedData || wrappedData.enabledCards.length === 0 || copyingRef.current) {
      return;
    }
    copyingRef.current = true;
    const run = ++copyRun.current;
    const cards = wrappedData.enabledCards;
    setImageAction("batch");
    setGalleryAction(null);
    setBatchProgress({ done: 0, total: cards.length, phase: "capturing" });
    setCopyStatus(null);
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
        const dataUrl = await capturePoster(node);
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
      : t("批量导出全部卡片 (PNG)");

  const copyButtonLabel =
    imageAction === "copy"
      ? t("正在复制…")
      : isStoryMode
        ? t("复制当前卡")
        : isLongMode
          ? t("复制长图")
          : t("复制图片");

  return (
    <div className="report-page">
      <aside className="report-page-params">
        <ReportPeriodControls
          query={query}
          effectiveOffset={effectiveOffset}
          effectiveIncludeCurrent={effectiveIncludeCurrent}
          help={periodStatus.help}
          disabled={loading || copying}
          onKindChange={handleKindChange}
          onQueryChange={updateQuery}
        />
        {usesWrappedSkin ? (
          <WrappedSkinPicker
            selectedSkinId={preference.wrappedSkinId}
            disabled={copying}
            onSelect={selectWrappedSkin}
          />
        ) : (
          <SharePosterStyles
            selectedStyleId={preference.posterStyleId}
            disabled={copying}
            onSelect={selectPosterStyle}
          />
        )}
        {!loading && !reportError && reportDto?.has_data ? (
          <ReportNarrativePanel
            key={currentPeriodKey}
            period={narrativePeriod}
            periodKey={currentPeriodKey}
            semanticFingerprint={semanticDto?.distilled_fingerprint ?? null}
            semanticRunning={semanticRunning}
            disabled={copying}
            activeNarrative={localeMatchedNarrative}
            narrativeEnabled={narrativeEnabled && localeMatchedNarrative != null}
            onNarrativeChange={(nextDto, enabled) => {
              setNarrativeDto(nextDto);
              setNarrativeEnabled(enabled);
            }}
          />
        ) : null}
        <div className="report-dialog-copy">
          {isGalleryMode ? (
            <>
              <Button
                variant="accent"
                disabled={!canBatchExport}
                onClick={() => void batchExportGalleryPngs()}
              >
                {batchButtonLabel}
              </Button>
              {!loading && !reportError && wrappedData ? (
                <p className="report-gallery-sidebar-hint">
                  {t("点击右侧任意卡片下方按钮，单独复制、另存 2× PNG 或导出矢量 SVG。")}
                </p>
              ) : null}
            </>
          ) : (
            <>
              <Button
                variant="accent"
                onClick={() => void shareActiveImage()}
                disabled={!canCopy}
              >
                <Icon name="copy" size={14} />
                {copyButtonLabel}
              </Button>
              <Button disabled={!canCopy} onClick={() => void shareActiveImage(true)}>
                {imageAction === "save" ? t("正在保存…") : t("另存 PNG")}
              </Button>
              {isStoryMode || isLongMode ? (
                <Button disabled={!canCopy} onClick={() => void exportActiveSvg()}>
                  {imageAction === "svg" ? t("正在导出…") : t("导出矢量 SVG")}
                </Button>
              ) : null}
            </>
          )}
          {copyStatus ? (
            <p
              className={`report-dialog-copy-status is-${copyStatus.tone}`}
              role={copyStatus.tone === "error" ? "alert" : "status"}
            >
              {copyStatus.text}
            </p>
          ) : null}
        </div>
      </aside>
      <section className="report-page-stage" aria-live="polite">
        <header className="report-page-header">
          <div className="report-page-header-left">
            <div className="report-page-header-range">
              <span className="report-dialog-range">{rangeLabel}</span>
              {!loading && reportDto?.is_in_progress ? (
                <span className="report-in-progress-badge">
                  {inProgressAnnotation(reportDto.end_date)}
                </span>
              ) : null}
            </div>
            {yearYtdFellBack ? (
              <p className="report-fallback-note">
                {t("今年尚无消耗记录，已自动切至最近有记录的年份")}
              </p>
            ) : null}
          </div>
          <div className="report-page-header-actions">
            <Segmented
              ariaLabel={t("报告视图")}
              value={preference.viewMode}
              options={VIEW_MODE_OPTIONS}
              disabled={copying}
              onChange={(next) => updatePreference({ viewMode: next })}
            />
            <button
              type="button"
              role="switch"
              aria-checked={preference.privacyMask}
              className={
                preference.privacyMask
                  ? "report-privacy-toggle is-active"
                  : "report-privacy-toggle"
              }
              disabled={copying}
              onClick={() => updatePreference({ privacyMask: !preference.privacyMask })}
            >
              <span className="report-privacy-dot" aria-hidden="true" />
              <span>{t("隐私打码")}</span>
            </button>
          </div>
        </header>
        {semanticRunning || semanticHint ? (
          <div className="report-semantic-bar" role="status" data-semantic-bar="true">
            {semanticRunning ? (
              <span className="report-semantic-progress" data-semantic-progress="true">
                <Spinner size={12} />
                <span>
                  {semanticProgress && semanticProgress.total > 0
                    ? t("正在分析本机对话语义 ({done}/{total})…", {
                        done: semanticProgress.done,
                        total: semanticProgress.total,
                      })
                    : t("正在分析本机对话语义…")}
                </span>
              </span>
            ) : (
              <span className="report-semantic-hint" data-semantic-hint="true">
                {semanticHint}
              </span>
            )}
          </div>
        ) : null}
        <div className="report-dialog-preview">
          {loading ? (
            <div className="report-dialog-status">
              <Spinner size={22} />
              <span>{periodStatus.loading}</span>
            </div>
          ) : null}
          {!loading && reportError ? (
            <EmptyState
              icon="alertTriangle"
              tone="warn"
              title={periodStatus.failed}
              hint={reportError}
            />
          ) : null}
          {!loading && !reportError && reportDto && !reportDto.has_data ? (
            <EmptyState
              icon="calendar"
              title={t("这个周期没有消耗记录")}
              hint={periodStatus.emptyHint}
            />
          ) : null}
          {!loading && !reportError && isStoryMode && wrappedData ? (
            <ReportStoryDeck
              data={wrappedData}
              skinId={preference.wrappedSkinId}
              activeIndex={storyIndex}
              disabled={copying}
              cardRef={storyCardRef}
              onIndexChange={setStoryIndex}
            />
          ) : null}
          {!loading && !reportError && isGalleryMode && wrappedData ? (
            <ReportCardGallery
              data={wrappedData}
              skinId={preference.wrappedSkinId}
              aspect={preference.galleryAspect}
              disabled={copying}
              activeAction={galleryAction}
              cardNodesRef={galleryCardNodesRef}
              onAspectChange={selectGalleryAspect}
              onShareCard={shareGalleryCard}
              onExportCardSvg={exportGalleryCardSvg}
            />
          ) : null}
          {!loading && !reportError && isLongMode && wrappedData ? (
            <ReportPreviewFrame fitMode="width">
              <WrappedLongPoster
                data={wrappedData}
                skinId={preference.wrappedSkinId}
                posterRef={longPosterRef}
              />
            </ReportPreviewFrame>
          ) : null}
          {!loading && !reportError && preference.viewMode === "classic" && posterData ? (
            <ReportPreviewFrame>
              <ReportPoster
                data={posterData}
                posterRef={posterRef}
                styleId={preference.posterStyleId}
              />
            </ReportPreviewFrame>
          ) : null}
        </div>
      </section>
    </div>
  );
}
