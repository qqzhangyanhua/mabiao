import { useReportData } from "../hooks/useReportData";
import { useEffect, useMemo, useState } from "react";
import { Icon } from "../icons";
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
  MAX_SHARE_SIGNATURE_LENGTH,
  sanitizeShareSignature,
  saveSharePreference,
  type GalleryAspectRatio,
  type ReportViewMode,
  type SharePreference,
} from "../lib/sharePreference";
import { semanticCoverageHint, toWrappedViewModel } from "../lib/wrappedCopy";
import { buildAnnualCompactViewModel } from "../lib/wrappedAnnualCompact";
import { compactLongExcluded, filterLongPosterViewModel } from "../lib/wrappedLongSections";
import { ReportPoster } from "../report/ReportPoster";
import type { ReportPosterStyleId } from "../report/posterStyleRegistry";
import type { WrappedSkinId } from "../report/wrapped/skinRegistry";
import { WrappedAnnualCompactPoster } from "../report/wrapped/WrappedAnnualCompactPoster";
import { WrappedLongPoster } from "../report/wrapped/WrappedLongPoster";
import type {
  ReportCardId,
  ReportPeriodKind,
} from "../types";
import { EmptyState } from "./EmptyState";
import { useReportExport } from "../hooks/useReportExport";
import { statisticsGallery } from "../lib/wrappedAnnualCards";
import { ReportCardGallery } from "./ReportCardGallery";
import { ReportLongToolbar } from "./ReportLongToolbar";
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

const VIEW_MODE_OPTIONS: { value: ReportViewMode; label: string }[] = [
  { value: "story", label: "故事流" },
  { value: "gallery", label: "卡片墙" },
  { value: "long", label: "浓缩长图" },
  { value: "compact", label: "简版" },
  { value: "classic", label: "经典海报" },
];

export type ReportPosition = { query: ReportPeriodQuery; card: ReportCardId; sourceMode: boolean };

export function ReportPage({ initial, onOpenDay, onResume }: {
  onResume?: () => void;
  initial?: ReportPosition;
  onOpenDay?: (date: string, position: ReportPosition) => void;
}) {
  const { locale } = useI18n();
  const [preference, setPreference] = useState<SharePreference>(loadSharePreference);
  const [storyCard, setStoryCard] = useState<ReportCardId>(initial?.card ?? "cover");
  const [excluded, setExcluded] = useState<ReportCardId[]>([]);
  const [longExcluded, setLongExcluded] = useState<ReportCardId[]>([]);
  const [statsOnly, setStatsOnly] = useState(false);
  const [sourceMode, setSourceMode] = useState(initial?.sourceMode ?? false);
  const [inspectorOpen, setInspectorOpen] = useState(true);
  const [query, setQuery] = useState<ReportPeriodQuery>(() => initial?.query ?? ({
    kind: "week",
    offset: 0,
    includeCurrent: false,
    customFrom: weekStartFromOffset(0),
    customTo: lastCompletedWeekEnd(),
  }));
  useEffect(() => {
    if (initial) onResume?.();
  }, [initial, onResume]);
  const openDay = useMemo(
    () =>
      onOpenDay
        ? (date: string) => onOpenDay(date, { query, card: storyCard, sourceMode })
        : undefined,
    [onOpenDay, query, storyCard, sourceMode],
  );
  const { reportDto, loading, reportError, semanticProgress, semanticDto,
    narrativeDto, setNarrativeDto, narrativeEnabled, setNarrativeEnabled } = useReportData(query);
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
  const viewOptions = useMemo(
    () => ({
      privacyMask: preference.privacyMask,
      hideCost: preference.hideCost,
      signature: preference.signature,
    }),
    [preference.privacyMask, preference.hideCost, preference.signature],
  );
  const localeMatchedNarrative = useMemo(
    () => workNotesDtoForLanguage(narrativeDto, locale),
    [narrativeDto, locale],
  );
  const activeNarrative = narrativeEnabled ? localeMatchedNarrative : null;
  const activeViewMode: ReportViewMode = preference.viewMode;
  const posterData = useMemo(
    () => (reportDto && !loading ? toPosterViewModel(reportDto, viewOptions) : null),
    [reportDto, loading, viewOptions],
  );
  const statsOnlyGallery = statsOnly && activeViewMode === "gallery";
  const effectiveReportDto = useMemo(
    () =>
      reportDto && statsOnlyGallery && reportDto.wrapped.rhythm?.heatmap_days
        ? {
            ...reportDto,
            wrapped: {
              ...reportDto.wrapped,
              rhythm: { ...reportDto.wrapped.rhythm, heatmap_days: null },
            },
          }
        : reportDto,
    [reportDto, statsOnlyGallery],
  );
  const fullData = useMemo(
    () =>
      effectiveReportDto && !loading
        ? toWrappedViewModel(effectiveReportDto, viewOptions, semanticDto, activeNarrative)
        : null,
    [effectiveReportDto, loading, viewOptions, semanticDto, activeNarrative],
  );
  const preview = useMemo(
    () => (fullData && statsOnlyGallery ? statisticsGallery(fullData) : fullData),
    [fullData, statsOnlyGallery],
  );
  const wrappedData = useMemo(
    () =>
      preview?.rhythm
        ? {
            ...preview,
            rhythm: { ...preview.rhythm, sourceMode, onSourceModeChange: setSourceMode, openDay },
          }
        : preview,
    [preview, sourceMode, openDay],
  );
  const annualCompactData = useMemo(
    () =>
      effectiveReportDto && !loading && wrappedData
        ? buildAnnualCompactViewModel(effectiveReportDto, wrappedData, semanticDto, viewOptions)
        : null,
    [effectiveReportDto, loading, wrappedData, semanticDto, viewOptions],
  );
  const longExportData = useMemo(
    () => (wrappedData ? filterLongPosterViewModel(wrappedData, longExcluded) : null),
    [wrappedData, longExcluded],
  );
  const cards = useMemo(() => wrappedData?.enabledCards ?? [], [wrappedData?.enabledCards]);
  const selected = useMemo(
    () => cards.filter((id) => !excluded.includes(id)),
    [cards, excluded],
  );
  const storyIndex = Math.max(0, cards.indexOf(storyCard));
  const {
    posterRef, storyCardRef, longPosterRef, compactPosterRef, galleryCardNodesRef, copyingRef,
    imageAction, copying, galleryAction, copyStatus, setCopyStatus,
    batchExportGalleryPngs, batchButtonLabel, shareActiveImage, copyButtonLabel,
    exportActiveSvg, shareGalleryCard, exportGalleryCardSvg, copyShareCaption,
  } = useReportExport(
    reportDto,
    activeViewMode === "long" ? longExportData : wrappedData,
    annualCompactData,
    preference,
    storyIndex,
    selected,
  );
  const previewData = useMemo(
    () =>
      copying && wrappedData?.rhythm
        ? {
            ...wrappedData,
            rhythm: { ...wrappedData.rhythm, onSourceModeChange: undefined, openDay: undefined },
          }
        : wrappedData,
    [copying, wrappedData],
  );
  const longPreviewData = useMemo(
    () => (previewData ? filterLongPosterViewModel(previewData, longExcluded) : null),
    [previewData, longExcluded],
  );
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
  const semanticError =
    !loading && !reportError && Boolean(reportDto?.has_data) && semanticProgress?.status === "error"
      ? semanticProgress.error
      : null;
  const semanticHint =
    !loading && !reportError && Boolean(reportDto?.has_data)
      ? semanticError ?? semanticCoverageHint(semanticDto)
      : null;
  const isStoryMode = activeViewMode === "story";
  const isGalleryMode = activeViewMode === "gallery";
  const isLongMode = activeViewMode === "long";
  const isCompactMode = activeViewMode === "compact";
  const usesWrappedSkin = activeViewMode !== "classic";
  const canCopy =
    !copying &&
    !reportError &&
    (isCompactMode
      ? Boolean(annualCompactData)
      : isStoryMode || isLongMode
        ? Boolean(wrappedData)
        : Boolean(posterData));
  const canCopyCaption =
    !loading &&
    !copying &&
    !reportError &&
    Boolean(reportDto?.has_data);
  const canBatchExport =
    !loading &&
    !copying &&
    !reportError &&
    selected.length > 0;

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
    setStoryCard("cover");
    setExcluded([]);
    setLongExcluded([]);
    setCopyStatus(null);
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

  function inspectGalleryCard(cardId: ReportCardId) {
    if (copyingRef.current) {
      return;
    }
    setStoryCard(cardId);
    updatePreference({ viewMode: "story" });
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

  const stageSkinAttr = usesWrappedSkin
    ? preference.wrappedSkinId
    : `classic-${preference.posterStyleId}`;
  const semanticPct =
    semanticRunning && semanticProgress && semanticProgress.total > 0
      ? Math.min(100, Math.round((semanticProgress.done / semanticProgress.total) * 100))
      : null;

  return (
    <div
      className={inspectorOpen ? "report-page" : "report-page is-inspector-collapsed"}
      data-inspector-open={inspectorOpen ? "true" : "false"}
    >
      <aside className="report-page-params" aria-hidden={!inspectorOpen}>
        <div className="report-inspector-scroll">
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
          <section className="report-inspector-section report-customize-card">
            <div className="report-section-head">
              <span className="report-section-title">
                <Icon name="sliders" size={12} />
                <span>{t("分享定制")}</span>
              </span>
            </div>
            <div className="report-signature-field">
              <label className="report-signature-label" htmlFor="report-signature-input">
                {t("个人署名（可选）")}
              </label>
              <div className="report-signature-input-row">
                <span className="report-signature-prefix" aria-hidden="true">
                  <Icon name="atSign" size={12} />
                </span>
                <input
                  id="report-signature-input"
                  type="text"
                  className="report-signature-input"
                  value={preference.signature}
                  maxLength={MAX_SHARE_SIGNATURE_LENGTH}
                  placeholder="@yourname"
                  disabled={copying}
                  onChange={(event) =>
                    updatePreference({ signature: sanitizeShareSignature(event.target.value) })
                  }
                />
                {preference.signature ? (
                  <button
                    type="button"
                    className="report-signature-clear"
                    aria-label={t("清空署名")}
                    disabled={copying}
                    onClick={() => updatePreference({ signature: "" })}
                  >
                    ×
                  </button>
                ) : null}
              </div>
            </div>
            <div className="report-toggle-row">
              <label
                className="report-backdrop-toggle"
                title={t("导出 PNG 时自动加配皮肤同色实底外框与投影，保留圆角且防微信/社媒黑边")}
              >
                <input
                  type="checkbox"
                  checked={preference.pngBackdrop}
                  disabled={copying}
                  onChange={(event) => updatePreference({ pngBackdrop: event.target.checked })}
                />
                <span className="report-toggle-track" aria-hidden="true">
                  <span className="report-toggle-thumb" />
                </span>
                <span className="report-toggle-label">{t("PNG 外框衬底")}</span>
              </label>
              <span className="report-toggle-tag" aria-hidden="true">
                {t("防黑边")}
              </span>
            </div>
            {isGalleryMode ? (
              <div className="report-toggle-stack">
                <div className="report-toggle-row">
                  <label className="report-backdrop-toggle">
                    <input
                      type="checkbox"
                      checked={statsOnly}
                      disabled={copying}
                      onChange={(event) => {
                        setStatsOnly(event.target.checked);
                        setCopyStatus(null);
                      }}
                    />
                    <span className="report-toggle-track" aria-hidden="true">
                      <span className="report-toggle-thumb" />
                    </span>
                    <span className="report-toggle-label">{t("只分享统计")}</span>
                  </label>
                </div>
                {statsOnly ? (
                  <p className="report-gallery-sidebar-hint">
                    {t("仅保留统计卡，隐藏费用、项目和对话内容")}
                  </p>
                ) : null}
              </div>
            ) : null}
          </section>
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
        </div>
        <div className="report-dialog-copy">
          {isGalleryMode ? (
            <>
              <Button
                variant="accent"
                className="report-export-primary"
                disabled={!canBatchExport}
                onClick={() => void batchExportGalleryPngs()}
              >
                <Icon name="download" size={14} />
                <span>{batchButtonLabel}</span>
              </Button>
              <div className="report-export-secondary is-single">
                <Button
                  className="report-export-sec-btn"
                  disabled={!canCopyCaption}
                  onClick={() => void copyShareCaption(statsOnlyGallery)}
                >
                  <Icon name="chat" size={13} />
                  <span>{t("复制配文")}</span>
                </Button>
              </div>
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
                className="report-export-primary"
                onClick={() => void shareActiveImage()}
                disabled={!canCopy}
              >
                <Icon name="copy" size={14} />
                <span>{copyButtonLabel}</span>
              </Button>
              <div
                className={
                  isStoryMode || isLongMode || isCompactMode
                    ? "report-export-secondary is-three"
                    : "report-export-secondary is-two"
                }
              >
                <Button
                  className="report-export-sec-btn"
                  disabled={!canCopy}
                  onClick={() => void shareActiveImage(true)}
                >
                  <Icon name="download" size={13} />
                  <span>{imageAction === "save" ? t("正在保存…") : t("另存 PNG")}</span>
                </Button>
                {isStoryMode || isLongMode || isCompactMode ? (
                  <Button
                    className="report-export-sec-btn"
                    disabled={!canCopy}
                    onClick={() => void exportActiveSvg()}
                  >
                    <Icon name="instruction" size={13} />
                    <span>{imageAction === "svg" ? t("正在导出…") : t("导出矢量 SVG")}</span>
                  </Button>
                ) : null}
                <Button
                  className="report-export-sec-btn"
                  disabled={!canCopyCaption}
                  onClick={() => void copyShareCaption(false)}
                >
                  <Icon name="chat" size={13} />
                  <span>{t("复制配文")}</span>
                </Button>
              </div>
            </>
          )}
          {copyStatus ? (
            <p
              className={`report-dialog-copy-status is-${copyStatus.tone}`}
              role={copyStatus.tone === "error" ? "alert" : "status"}
            >
              <Icon
                name={copyStatus.tone === "error" ? "alertTriangle" : "checkCircle"}
                size={13}
              />
              <span>{copyStatus.text}</span>
            </p>
          ) : null}
        </div>
      </aside>
      <section className="report-page-stage" data-stage-skin={stageSkinAttr} aria-live="polite">
        <header className="report-page-header">
          <div className="report-page-header-left">
            <div className="report-page-header-range">
              <button
                type="button"
                className={
                  inspectorOpen
                    ? "report-inspector-toggle is-active"
                    : "report-inspector-toggle"
                }
                aria-pressed={inspectorOpen}
                aria-label={inspectorOpen ? t("收起配置栏") : t("展开配置栏")}
                title={inspectorOpen ? t("收起配置栏") : t("展开配置栏")}
                onClick={() => setInspectorOpen((prev) => !prev)}
              >
                <Icon name="panelLeft" size={15} />
              </button>
              <span className="report-range-pill">
                <Icon name="calendar" size={13} className="report-range-icon" />
                <span className="report-dialog-range">{rangeLabel}</span>
              </span>
              {!loading && reportDto?.is_in_progress ? (
                <span className="report-in-progress-badge">
                  <span className="report-live-dot" aria-hidden="true" />
                  <span>{inProgressAnnotation(reportDto.end_date)}</span>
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
              value={activeViewMode}
              options={VIEW_MODE_OPTIONS}
              disabled={copying}
              onChange={(next) => updatePreference({ viewMode: next })}
            />
            <span className="report-header-divider" aria-hidden="true" />
            <div className="report-privacy-group">
              <button
                type="button"
                role="switch"
                aria-checked={preference.hideCost}
                className={
                  preference.hideCost
                    ? "report-privacy-toggle is-active"
                    : "report-privacy-toggle"
                }
                disabled={copying}
                onClick={() => updatePreference({ hideCost: !preference.hideCost })}
              >
                <Icon name="eyeOff" size={13} />
                <span>{t("隐藏费用")}</span>
              </button>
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
                <Icon name="shield" size={13} />
                <span>{t("隐私打码")}</span>
              </button>
            </div>
          </div>
        </header>
        {semanticRunning || semanticHint ? (
          <div className="report-semantic-bar" role="status" data-semantic-bar="true">
            {semanticRunning ? (
              <div className="report-semantic-progress-wrap">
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
                {semanticPct !== null ? (
                  <span className="report-semantic-meter" aria-hidden="true">
                    <span
                      className="report-semantic-meter-fill"
                      style={{ width: `${semanticPct}%` }}
                    />
                  </span>
                ) : null}
              </div>
            ) : (
              <span className="report-semantic-hint" data-semantic-hint="true">
                <Icon name="info" size={13} />
                <span>{semanticHint}</span>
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
          {!loading && !reportError && isStoryMode && previewData ? (
            <ReportStoryDeck
              data={previewData}
              skinId={preference.wrappedSkinId}
              review={reportDto?.wrapped.annual_review}
              onOpenDay={openDay}
              activeIndex={storyIndex}
              disabled={copying}
              cardRef={storyCardRef}
              onIndexChange={(index) => setStoryCard(cards[index])}
            />
          ) : null}
          {!loading && !reportError && isGalleryMode && previewData ? (
            <ReportCardGallery
              data={previewData}
              skinId={preference.wrappedSkinId}
              aspect={preference.galleryAspect}
              disabled={copying}
              selected={selected}
              onToggle={(id) => {
                setCopyStatus(null);
                setExcluded((prev) => prev.includes(id) ? prev.filter((v) => v !== id) : [...prev, id]);
              }}
              onSelectAll={() => {
                setCopyStatus(null);
                setExcluded([]);
              }}
              onSelectCompact={() => {
                setCopyStatus(null);
                setExcluded(compactLongExcluded(cards));
              }}
              activeAction={galleryAction}
              cardNodesRef={galleryCardNodesRef}
              onAspectChange={selectGalleryAspect}
              onShareCard={shareGalleryCard}
              onExportCardSvg={exportGalleryCardSvg}
              onInspectCard={inspectGalleryCard}
            />
          ) : null}
          {!loading && !reportError && isLongMode && previewData && longPreviewData ? (
            <div className="report-long-view">
              <ReportLongToolbar
                data={previewData}
                excluded={longExcluded}
                disabled={copying}
                onChangeExcluded={(next) => {
                  setCopyStatus(null);
                  setLongExcluded(next);
                }}
              />
              <ReportPreviewFrame fitMode="width">
                <WrappedLongPoster
                  data={longPreviewData}
                  skinId={preference.wrappedSkinId}
                  posterRef={longPosterRef}
                />
              </ReportPreviewFrame>
            </div>
          ) : null}
          {!loading && !reportError && isCompactMode && annualCompactData ? (
            <ReportPreviewFrame fitMode="contain">
              <WrappedAnnualCompactPoster
                data={annualCompactData}
                skinId={preference.wrappedSkinId}
                posterRef={compactPosterRef}
              />
            </ReportPreviewFrame>
          ) : null}
          {!loading && !reportError && activeViewMode === "classic" && posterData ? (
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
