import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { Icon } from "../icons";
import { exportImage } from "../lib/exportFile";
import { copyReportImage } from "../lib/copyReportImage";
import { consumeEscape } from "../lib/escapeShortcut";
import { humanStatus } from "../lib/format";
import { periodRangeLabel, periodStatusCopy, toPosterViewModel } from "../lib/reportCopy";
import {
  clampCustomRange,
  customPickerBounds,
  lastCompletedWeekEnd,
  latestSelectableDate,
  periodEndFromOffset,
  periodOffsetFromDate,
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
import { ReportPreviewFrame } from "./ReportPreviewFrame";
import { SharePosterStyles } from "./SharePosterStyles";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";
import { DatePicker } from "./ui/DatePicker";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

type CopyStatus = { tone: "ok" | "error"; text: string };

const PERIOD_KIND_OPTIONS = [
  { value: "week", label: "一周" },
  { value: "month", label: "一个月" },
  { value: "custom", label: "区间" },
] as const;

export function ReportDialog({ onClose }: { onClose: () => void }) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const posterRef = useRef<HTMLElement>(null);
  const copyRun = useRef(0);
  const copyingRef = useRef(false);
  const [openedWith] = useState(loadSharePreference);
  const [posterStyleId, setPosterStyleId] = useState<ReportPosterStyleId>(openedWith.posterStyleId);
  const [periodKind, setPeriodKind] = useState<ReportPeriodKind>("week");
  const [offset, setOffset] = useState(0);
  const [customFrom, setCustomFrom] = useState(() => weekStartFromOffset(0));
  const [customTo, setCustomTo] = useState(() => lastCompletedWeekEnd());
  const [weekDto, setWeekDto] = useState<ReportDto | null>(null);
  const [weekError, setWeekError] = useState<string | null>(null);
  const [weekLoading, setWeekLoading] = useState(true);
  const [imageAction, setImageAction] = useState<"copy" | "save" | null>(null);
  const copying = imageAction !== null;
  const [copyStatus, setCopyStatus] = useState<CopyStatus | null>(null);

  useEffect(() => {
    let cancelled = false;
    copyRun.current += 1;
    copyingRef.current = false;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- 切周期时先置 loading，避免沿用上一周海报
    setWeekLoading(true);
    setWeekError(null);
    setImageAction(null);
    setCopyStatus(null);
    void invoke<ReportDto>("get_report", {
      period: reportPeriodPayload(periodKind, offset, customFrom, customTo),
    })
      .then((next) => {
        if (!cancelled) {
          setWeekDto(next);
        }
      })
      .catch((caught: unknown) => {
        if (!cancelled) {
          setWeekError(humanStatus(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setWeekLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [customFrom, customTo, offset, periodKind]);

  useEffect(() => {
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const dialog = dialogRef.current;
    const focusable = () =>
      Array.from(
        dialog?.querySelectorAll<HTMLElement>(
          'button:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ) ?? [],
      );
    focusable()[0]?.focus();

    function onKeyDown(event: KeyboardEvent) {
      if (consumeEscape(event)) {
        onClose();
        return;
      }
      if (event.key !== "Tab") {
        return;
      }
      const controls = focusable();
      if (controls.length === 0) {
        event.preventDefault();
        dialog?.focus();
        return;
      }
      const first = controls[0];
      const last = controls[controls.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      previousFocus?.focus();
    };
  }, [onClose]);

  const rangeLabel = weekDto
    ? periodRangeLabel(weekDto.start_date, weekDto.end_date)
    : t("正在解析周期…");
  const periodStatus = periodStatusCopy(periodKind);
  const customBounds = customPickerBounds(customFrom, customTo);
  const weekPoster = weekDto && !weekLoading ? toPosterViewModel(weekDto) : null;
  const canCopy = Boolean(weekPoster) && !copying;

  function persistPreference(nextStyleId: ReportPosterStyleId = posterStyleId) {
    saveSharePreference({ posterStyleId: nextStyleId });
  }

  function selectPosterStyle(nextStyleId: ReportPosterStyleId) {
    if (copyingRef.current) {
      return;
    }
    setPosterStyleId(nextStyleId);
    setCopyStatus(null);
    persistPreference(nextStyleId);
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
        if (await exportImage(t("码表报告-{v0}.png", { v0: weekDto?.start_date ?? "report" }), dataUrl) && run === copyRun.current) {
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
    <div
      className="report-dialog-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        ref={dialogRef}
        className="report-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="report-dialog-title"
        tabIndex={-1}
      >
        <aside className="report-dialog-params">
          <header className="report-dialog-params-head">
            <h2 id="report-dialog-title">{t("分享")}</h2>
            <Button variant="icon" onClick={onClose} aria-label={t("关闭分享")}>
              <Icon name="close" size={15} />
            </Button>
          </header>
          <div className="report-dialog-period" title={periodStatus.help}>
            <div className="report-dialog-kind">
              <Segmented
                value={periodKind}
                options={PERIOD_KIND_OPTIONS}
                disabled={copying || weekLoading}
                ariaLabel={t("报告周期")}
                onChange={(next) => {
                  if (copyingRef.current) {
                    return;
                  }
                  if (next === "custom") {
                    const seedKind = periodKind === "custom" ? "week" : periodKind;
                    const nextRange = clampCustomRange(
                      weekDto?.start_date ?? periodStartFromOffset(seedKind, offset),
                      weekDto?.end_date ?? periodEndFromOffset(seedKind, offset),
                    );
                    setCustomFrom(nextRange.from);
                    setCustomTo(nextRange.to);
                  } else {
                    setOffset(0);
                  }
                  setPeriodKind(next);
                }}
              />
            </div>
            {periodKind === "custom" ? (
              <div className="report-dialog-custom-range">
                <DatePicker
                  ariaLabel={t("区间起始日")}
                  value={customFrom}
                  min={customBounds.fromMin}
                  max={customBounds.fromMax}
                  disabled={weekLoading || copying}
                  onChange={(day) => {
                    if (copyingRef.current) {
                      return;
                    }
                    const nextRange = clampCustomRange(day, customTo, new Date(), "from");
                    setCustomFrom(nextRange.from);
                    setCustomTo(nextRange.to);
                  }}
                />
                <span>{t("至")}</span>
                <DatePicker
                  ariaLabel={t("区间结束日")}
                  value={customTo}
                  min={customBounds.toMin}
                  max={customBounds.toMax}
                  disabled={weekLoading || copying}
                  onChange={(day) => {
                    if (copyingRef.current) {
                      return;
                    }
                    const nextRange = clampCustomRange(customFrom, day, new Date(), "to");
                    setCustomFrom(nextRange.from);
                    setCustomTo(nextRange.to);
                  }}
                />
              </div>
            ) : (
              <div className="report-dialog-period-nav">
                <Button
                  variant="icon"
                  aria-label={periodKind === "month" ? t("更早一月") : t("更早一周")}
                  onClick={() => {
                    if (copyingRef.current) {
                      return;
                    }
                    setOffset((value) => value + 1);
                  }}
                  disabled={weekLoading || copying}
                >
                  <Icon name="chevron" size={13} />
                </Button>
                <DatePicker
                  ariaLabel={periodKind === "month" ? t("选择月报日期") : t("选择周报日期")}
                  value={periodStartFromOffset(periodKind, offset)}
                  max={latestSelectableDate(periodKind)}
                  disabled={weekLoading || copying}
                  onChange={(day) => {
                    if (copyingRef.current) {
                      return;
                    }
                    setOffset(periodOffsetFromDate(periodKind, day));
                  }}
                />
                <Button
                  variant="icon"
                  aria-label={periodKind === "month" ? t("更近一月") : t("更近一周")}
                  onClick={() => {
                    if (copyingRef.current) {
                      return;
                    }
                    setOffset((value) => Math.max(0, value - 1));
                  }}
                  disabled={weekLoading || copying || offset === 0}
                >
                  <Icon name="chevron" size={13} className="flip" />
                </Button>
              </div>
            )}
            {weekDto ? <p className="report-dialog-range">{rangeLabel}</p> : null}
          </div>
          <SharePosterStyles
            selectedStyleId={posterStyleId}
            disabled={copying}
            onSelect={selectPosterStyle}
          />
          <div className="report-dialog-copy">
            <Button
              variant="accent"
              onClick={() => {
                if (copyingRef.current) {
                  return;
                }
                void sharePoster();
              }}
              disabled={!canCopy}
            >
              <Icon name="copy" size={14} />
              {imageAction === "copy" ? t("正在复制…") : t("复制图片")}
            </Button>
            <Button disabled={!canCopy} onClick={() => void sharePoster(true)}>{imageAction === "save" ? t("正在保存…") : t("另存 PNG")}</Button>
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
        <section className="report-dialog-preview" aria-live="polite">
          {weekLoading ? (
            <div className="report-dialog-status">
              <Spinner size={22} />
              <span>{periodStatus.loading}</span>
            </div>
          ) : null}
          {!weekLoading && weekError ? (
            <EmptyState
              icon="alertTriangle"
              tone="warn"
              title={periodStatus.failed}
              hint={weekError}
            />
          ) : null}
          {!weekLoading && !weekError && weekDto && !weekDto.has_data ? (
            <EmptyState
              icon="calendar"
              title={t("这个周期没有消耗记录")}
              hint={t(periodStatus.emptyHint)}
            />
          ) : null}
          {!weekLoading && !weekError && weekPoster ? (
            <ReportPreviewFrame>
              <ReportPoster data={weekPoster} posterRef={posterRef} styleId={posterStyleId} />
            </ReportPreviewFrame>
          ) : null}
        </section>
      </div>
    </div>
  );
}
