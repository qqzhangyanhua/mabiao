import { AnnualStoryActions } from "./AnnualStoryActions";
import type { ReportAnnualReview } from "../types";
import { useEffect, type Ref } from "react";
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

  return (
    <div className="report-story-deck">
      <div className="report-story-topbar">
        <div className="report-story-progress" role="tablist" aria-label={t("故事流进度")}>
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
                <span className="report-story-seg-label">{label}</span>
              </button>
            );
          })}
        </div>
        <span className="report-story-counter">
          {safeIndex + 1} / {count}
        </span>
      </div>

      <div className="report-story-stage">
        <button
          type="button"
          className="report-story-nav is-prev"
          aria-label={t("上一张卡片")}
          disabled={!canPrev}
          onClick={() => onIndexChange(safeIndex - 1)}
        >
          <Icon name="chevron" size={16} />
        </button>

        <div key={activeCardId} className="report-story-card-slot">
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
          disabled={!canNext}
          onClick={() => onIndexChange(safeIndex + 1)}
        >
          <Icon name="chevron" size={16} className="flip" />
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
      <p className="report-story-hint">
        {t("点击顶部进度条或按 ← / → / Space / 1-9 / 0 翻页")}
      </p>
    </div>
  );
}
