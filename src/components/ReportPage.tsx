import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { Icon } from "../icons";
import { exportImage } from "../lib/exportFile";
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
import { loadSharePreference, saveSharePreference } from "../lib/sharePreference";
import { capturePoster } from "../report/capturePoster";
import { ReportPoster } from "../report/ReportPoster";
import type { ReportPosterStyleId } from "../report/posterStyleRegistry";
import type { ReportDto, ReportPeriodKind } from "../types";
import { EmptyState } from "./EmptyState";
import { ReportPeriodControls, type ReportPeriodQuery } from "./ReportPeriodControls";
import { ReportPreviewFrame } from "./ReportPreviewFrame";
import { SharePosterStyles } from "./SharePosterStyles";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

type CopyStatus = { tone: "ok" | "error"; text: string };

export function ReportPage() {
  const posterRef = useRef<HTMLElement>(null);
  const copyRun = useRef(0);
  const copyingRef = useRef(false);
  const [openedWith] = useState(loadSharePreference);
  const [posterStyleId, setPosterStyleId] = useState<ReportPosterStyleId>(openedWith.posterStyleId);
  const [query, setQuery] = useState<ReportPeriodQuery>(() => ({
    kind: "week",
    offset: 0,
    includeCurrent: false,
    customFrom: weekStartFromOffset(0),
    customTo: lastCompletedWeekEnd(),
  }));
  const [reportDto, setReportDto] = useState<ReportDto | null>(null);
  const [reportError, setReportError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [imageAction, setImageAction] = useState<"copy" | "save" | null>(null);
  const copying = imageAction !== null;
  const [copyStatus, setCopyStatus] = useState<CopyStatus | null>(null);

  useEffect(() => {
    let cancelled = false;
    copyRun.current += 1;
    copyingRef.current = false;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- 切周期时先置 loading，避免沿用上一周期海报
    setLoading(true);
    setReportError(null);
    setImageAction(null);
    setCopyStatus(null);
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
          setReportDto(next);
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
  const posterData = reportDto && !loading ? toPosterViewModel(reportDto) : null;
  const canCopy = Boolean(posterData) && !copying;

  function updateQuery(updater: (prev: ReportPeriodQuery) => ReportPeriodQuery) {
    if (copyingRef.current) {
      return;
    }
    setQuery(updater);
  }

  function selectPosterStyle(nextStyleId: ReportPosterStyleId) {
    if (copyingRef.current) {
      return;
    }
    setPosterStyleId(nextStyleId);
    setCopyStatus(null);
    saveSharePreference({ posterStyleId: nextStyleId });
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

  async function sharePoster(save = false) {
    const node = posterRef.current;
    if (!node) {
      setCopyStatus({ tone: "error", text: t("找不到海报节点") });
      return;
    }
    if (copyingRef.current) {
      return;
    }
    copyingRef.current = true;
    const run = ++copyRun.current;
    setImageAction(save ? "save" : "copy");
    setCopyStatus(null);
    try {
      const dataUrl = await capturePoster(node);
      if (run !== copyRun.current) {
        return;
      }
      if (save) {
        const suffix =
          reportDto?.period_kind === "year"
            ? reportDto.start_date.slice(0, 4)
            : (reportDto?.start_date ?? "report");
        if (
          (await exportImage(t("码表报告-{v0}.png", { v0: suffix }), dataUrl)) &&
          run === copyRun.current
        ) {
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
      }
    }
  }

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
        <SharePosterStyles
          selectedStyleId={posterStyleId}
          disabled={copying}
          onSelect={selectPosterStyle}
        />
        <div className="report-dialog-copy">
          <Button
            variant="accent"
            onClick={() => void sharePoster()}
            disabled={!canCopy}
          >
            <Icon name="copy" size={14} />
            {imageAction === "copy" ? t("正在复制…") : t("复制图片")}
          </Button>
          <Button disabled={!canCopy} onClick={() => void sharePoster(true)}>
            {imageAction === "save" ? t("正在保存…") : t("另存 PNG")}
          </Button>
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
        </header>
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
          {!loading && !reportError && posterData ? (
            <ReportPreviewFrame>
              <ReportPoster data={posterData} posterRef={posterRef} styleId={posterStyleId} />
            </ReportPreviewFrame>
          ) : null}
        </div>
      </section>
    </div>
  );
}
