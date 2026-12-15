import { useRef } from "react";
import { Icon } from "../icons";
import { t } from "../i18n/index";
import type { GalleryAspectRatio } from "../lib/sharePreference";
import { wrappedCardLabel, type WrappedViewModel } from "../lib/wrappedCopy";
import type { WrappedSkinId } from "../report/wrapped/skinRegistry";
import { WrappedCard } from "../report/wrapped/WrappedCard";
import type { ReportCardId } from "../types";
import { ReportPreviewFrame } from "./ReportPreviewFrame";
import { Button } from "./ui/Button";
import { Segmented, type SegmentedOption } from "./ui/Segmented";

export type GalleryCardAction = {
  cardId: ReportCardId;
  action: "copy" | "save";
} | null;

const ASPECT_OPTIONS: readonly SegmentedOption<GalleryAspectRatio>[] = [
  { value: "9:16", label: "9:16 竖版" },
  { value: "1:1", label: "1:1 方图" },
  { value: "16:9", label: "16:9 横版" },
];

export function ReportCardGallery({
  data,
  skinId,
  aspect,
  disabled,
  activeAction,
  onAspectChange,
  onShareCard,
}: {
  data: WrappedViewModel;
  skinId: WrappedSkinId;
  aspect: GalleryAspectRatio;
  disabled: boolean;
  activeAction: GalleryCardAction;
  onAspectChange: (next: GalleryAspectRatio) => void;
  onShareCard: (cardId: ReportCardId, node: HTMLElement | null, save: boolean) => void;
}) {
  const cardRefs = useRef(new Map<ReportCardId, HTMLElement | null>());
  const cards = data.enabledCards;

  if (cards.length === 0) {
    return null;
  }

  return (
    <div className="report-gallery" data-gallery-aspect={aspect}>
      <div className="report-gallery-topbar">
        <div className="report-gallery-aspect">
          <span className="report-gallery-aspect-label">{t("卡片画幅")}</span>
          <Segmented
            ariaLabel={t("卡片画幅")}
            value={aspect}
            options={ASPECT_OPTIONS}
            disabled={disabled}
            onChange={onAspectChange}
          />
        </div>
        <span className="report-gallery-count">
          {t("共 {count} 张卡片", { count: cards.length })}
        </span>
      </div>

      <div className="report-gallery-scroll">
        <div className={`report-gallery-grid is-aspect-${aspect.replace(":", "-")}`}>
          {cards.map((cardId, index) => {
            const label = wrappedCardLabel(cardId);
            const isCopyingThis =
              activeAction?.cardId === cardId && activeAction.action === "copy";
            const isSavingThis =
              activeAction?.cardId === cardId && activeAction.action === "save";

            return (
              <section key={cardId} className="report-gallery-tile" data-gallery-card={cardId}>
                <div className={`report-gallery-preview is-aspect-${aspect.replace(":", "-")}`}>
                  <ReportPreviewFrame>
                    <WrappedCard
                      data={data}
                      cardId={cardId}
                      skinId={skinId}
                      aspect={aspect}
                      stepIndex={index}
                      totalSteps={cards.length}
                      cardDomId={`wrapped-card-${cardId}`}
                      cardRef={(node) => {
                        if (node) {
                          cardRefs.current.set(cardId, node);
                        } else {
                          cardRefs.current.delete(cardId);
                        }
                      }}
                    />
                  </ReportPreviewFrame>
                </div>

                <div className="report-gallery-tile-foot">
                  <span className="report-gallery-tile-title">
                    <span className="report-gallery-tile-step">
                      {String(index + 1).padStart(2, "0")}
                    </span>
                    <span>{label}</span>
                  </span>
                  <div className="report-gallery-tile-actions">
                    <Button
                      aria-label={t("复制「{card}」PNG", { card: label })}
                      disabled={disabled}
                      onClick={() => onShareCard(cardId, cardRefs.current.get(cardId) ?? null, false)}
                    >
                      <Icon name="copy" size={13} />
                      {isCopyingThis ? t("正在复制…") : t("复制 PNG")}
                    </Button>
                    <Button
                      aria-label={t("另存「{card}」PNG", { card: label })}
                      disabled={disabled}
                      onClick={() => onShareCard(cardId, cardRefs.current.get(cardId) ?? null, true)}
                    >
                      {isSavingThis ? t("正在保存…") : t("另存 PNG")}
                    </Button>
                  </div>
                </div>
              </section>
            );
          })}
        </div>
      </div>
    </div>
  );
}
