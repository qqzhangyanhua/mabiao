import { AnnualStoryActions } from "./AnnualStoryActions";
import type { ReportAnnualReview } from "../types";
import { useEffect, useState, type Ref } from "react";
import { Icon } from "../icons";
import { t } from "../i18n/index";
import { isTypingTarget } from "../hooks/useKeyboardShortcuts";
import { wrappedCardLabel, type WrappedViewModel } from "../lib/wrappedCopy";
import type { WrappedSkinId } from "../report/wrapped/skinRegistry";
import { WrappedCard } from "../report/wrapped/WrappedCard";
import { ReportPreviewFrame } from "./ReportPreviewFrame";

function isInteractiveControl(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  return Boolean(
    target.closest(
      'button, a[href], summary, [role="button"], [role="switch"], [role="radio"], [role="tab"], [role="checkbox"]',
    ),
  );
}

export function ReportStoryDeck({
  data,
  skinId,
  review,
  onOpenDay,
  activeIndex,
  disabled,
  cardRef,
  onIndexChange,
}: {
  data: WrappedViewModel;
  skinId: WrappedSkinId;
  review?: ReportAnnualReview;
  onOpenDay?: (date: string) => void;
  activeIndex: number;
  disabled: boolean;
  cardRef: Ref<HTMLElement | null>;
  onIndexChange: (nextIndex: number) => void;
}) {
  const cards = data.enabledCards;
  const count = cards.length;
  const safeIndex = Math.min(Math.max(activeIndex, 0), Math.max(count - 1, 0));
  const activeCardId = cards[safeIndex];
  const [navState, setNavState] = useState<{
    index: number;
    dir: "next" | "prev" | "none";
  }>({ index: safeIndex, dir: "none" });
  if (navState.index !== safeIndex) {
    setNavState({
      index: safeIndex,
      dir: safeIndex > navState.index ? "next" : "prev",
    });
  }

  useEffect(() => {
    if (count === 0) {
      return;
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented || disabled || event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }
      if (isTypingTarget(event.target)) {
        return;
      }
      if (event.key === " ") {
        if (isInteractiveControl(event.target)) {
          return;
        }
        event.preventDefault();
        if (safeIndex < count - 1) {
          onIndexChange(safeIndex + 1);
        }
        return;
      }
      if (event.key === "ArrowRight") {
        event.preventDefault();
        if (safeIndex < count - 1) {
          onIndexChange(safeIndex + 1);
        }
        return;
      }
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        if (safeIndex > 0) {
          onIndexChange(safeIndex - 1);
        }
        return;
      }
      if (/^[0-9]$/.test(event.key)) {
        const target = event.key === "0" ? 9 : Number(event.key) - 1;
        if (target < count) {
          event.preventDefault();
          onIndexChange(target);
        }
      }
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [count, disabled, onIndexChange, safeIndex]);

  if (!activeCardId) {
    return null;
  }

  const canPrev = safeIndex > 0 && !disabled;
  const canNext = safeIndex < count - 1 && !disabled;
  const activeLabel = wrappedCardLabel(activeCardId, data);
  const prevCardId = safeIndex > 0 ? cards[safeIndex - 1] : undefined;
  const nextCardId = safeIndex < count - 1 ? cards[safeIndex + 1] : undefined;
  const prevLabel = prevCardId ? wrappedCardLabel(prevCardId, data) : null;
  const nextLabel = nextCardId ? wrappedCardLabel(nextCardId, data) : null;
  const denseTabs = count > 6;
  const slotDirClass =
    navState.dir === "next"
      ? "report-story-card-slot is-dir-next"
      : navState.dir === "prev"
        ? "report-story-card-slot is-dir-prev"
        : "report-story-card-slot";

  return (
    <div className="report-story-deck">
      <div className="report-story-topbar">
        <div className="report-story-chapter-head">
          <div className="report-story-chapter-current">
            <span className="report-story-step-pill">
              {String(safeIndex + 1).padStart(2, "0")}
            </span>
            <span className="report-story-chapter-name">{activeLabel}</span>
          </div>
          <span className="report-story-counter">
            {safeIndex + 1} / {count}
          </span>
        </div>
        <div
          className={denseTabs ? "report-story-progress is-dense" : "report-story-progress"}
          role="tablist"
          aria-label={t("故事流进度")}
        >
          {cards.map((cardId, index) => {
            const label = wrappedCardLabel(cardId, data);
            const active = index === safeIndex;
            const passed = index < safeIndex;
            return (
              <button
                key={cardId}
                type="button"
                role="tab"
                aria-selected={active}
                aria-label={`${index + 1}. ${label}`}
                title={`${index + 1}. ${label}`}
                disabled={disabled}
                className={
                  active
                    ? "report-story-seg is-active"
                    : passed
                      ? "report-story-seg is-passed"
                      : "report-story-seg"
                }
                onClick={() => onIndexChange(index)}
              >
                <span className="report-story-seg-bar" aria-hidden="true" />
                {!denseTabs ? <span className="report-story-seg-label">{label}</span> : null}
              </button>
            );
          })}
        </div>
      </div>

      <div className="report-story-stage">
        <button
          type="button"
          className="report-story-nav is-prev"
          aria-label={t("上一张卡片")}
          title={prevLabel ? t("上一张：{card}", { card: prevLabel }) : t("上一张卡片")}
          disabled={!canPrev}
          onClick={() => onIndexChange(safeIndex - 1)}
        >
          <Icon name="chevron" size={18} />
        </button>

        <div key={activeCardId} className={slotDirClass}>
          <ReportPreviewFrame>
            <WrappedCard
              data={data}
              cardId={activeCardId}
              skinId={skinId}
              stepIndex={safeIndex}
              totalSteps={count}
              interactive={!disabled}
              cardRef={cardRef}
            />
          </ReportPreviewFrame>
        </div>

        <button
          type="button"
          className="report-story-nav is-next"
          aria-label={t("下一张卡片")}
          title={nextLabel ? t("下一张：{card}", { card: nextLabel }) : t("下一张卡片")}
          disabled={!canNext}
          onClick={() => onIndexChange(safeIndex + 1)}
        >
          <Icon name="chevron" size={18} className="flip" />
        </button>
      </div>

      {review && (activeCardId === "annual_review" || activeCardId === "annual_moments") ? (
        <AnnualStoryActions
          review={review}
          card={activeCardId}
          disabled={disabled}
          onOpenDay={onOpenDay}
        />
      ) : null}

      <div className="report-story-hint" aria-label={t("点击顶部进度条或按 ← / → / Space / 1-9 / 0 翻页")}>
        <span className="report-story-kbd-group">
          <kbd className="report-kbd">←</kbd>
          <kbd className="report-kbd">→</kbd>
          <kbd className="report-kbd">Space</kbd>
          <span>{t("翻页")}</span>
        </span>
        <span className="report-story-kbd-sep" aria-hidden="true">
          ·
        </span>
        <span className="report-story-kbd-group">
          <kbd className="report-kbd">1–9</kbd>
          <kbd className="report-kbd">0</kbd>
          <span>{t("跳至第 1–10 卡")}</span>
        </span>
      </div>
    </div>
  );
}
