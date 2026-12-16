import { useRef, type RefObject } from "react";
import { Icon } from "../icons";
import { t } from "../i18n/index";
import type { GalleryAspectRatio } from "../lib/sharePreference";
import { wrappedCardLabel, type WrappedViewModel } from "../lib/wrappedCopy";
import { compactLongExcluded, isSameCardExclusion } from "../lib/wrappedLongSections";
import type { WrappedSkinId } from "../report/wrapped/skinRegistry";
import { WrappedCard } from "../report/wrapped/WrappedCard";
import type { ReportCardId } from "../types";
import { ReportPreviewFrame } from "./ReportPreviewFrame";
import { Button } from "./ui/Button";
import { Segmented, type SegmentedOption } from "./ui/Segmented";

export type GalleryCardAction = {
  cardId: ReportCardId;
  action: "copy" | "save" | "svg";
} | null;

const ASPECT_OPTIONS: readonly SegmentedOption<GalleryAspectRatio>[] = [
  { value: "9:16", label: "9:16 竖版" },
  { value: "3:4", label: "3:4 社媒" },
  { value: "1:1", label: "1:1 方图" },
  { value: "16:9", label: "16:9 横版" },
];

export function ReportCardGallery({
  data,
  skinId,
  aspect,
  disabled,
  selected,
  onToggle,
  onSelectAll,
  onSelectCompact,
  activeAction,
  cardNodesRef,
  onAspectChange,
  onShareCard,
  onExportCardSvg,
}: {
  data: WrappedViewModel;
  skinId: WrappedSkinId;
  aspect: GalleryAspectRatio;
  disabled: boolean;
  selected?: ReportCardId[];
  onToggle?: (id: ReportCardId) => void;
  onSelectAll?: () => void;
  onSelectCompact?: () => void;
  activeAction: GalleryCardAction;
  cardNodesRef?: RefObject<Map<ReportCardId, HTMLElement>>;
  onAspectChange: (next: GalleryAspectRatio) => void;
  onShareCard: (cardId: ReportCardId, node: HTMLElement | null, save: boolean) => void;
  onExportCardSvg?: (cardId: ReportCardId) => void;
}) {
  const internalCardRefs = useRef(new Map<ReportCardId, HTMLElement>());
  const cardRefs = cardNodesRef ?? internalCardRefs;
  const cards = data.enabledCards;

  if (cards.length === 0) {
    return null;
  }

  const selectedList = selected ?? cards;
  const excludedList = cards.filter((id) => !selectedList.includes(id));
  const compactExcluded = compactLongExcluded(cards);
  const isAllSelected = selectedList.length === cards.length;
  const isCompactSelected =
    compactExcluded.length > 0 && isSameCardExclusion(cards, excludedList, compactExcluded);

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
        <div className="report-gallery-meta">
          {onToggle && onSelectAll && onSelectCompact ? (
            <div className="report-long-presets" role="group" aria-label={t("批量导出预设")}>
              <button
                type="button"
                className={isAllSelected ? "report-long-preset is-active" : "report-long-preset"}
                aria-pressed={isAllSelected}
                disabled={disabled}
                onClick={onSelectAll}
              >
                {t("全选")}
              </button>
              {compactExcluded.length > 0 ? (
                <button
                  type="button"
                  className={isCompactSelected ? "report-long-preset is-active" : "report-long-preset"}
                  aria-pressed={isCompactSelected}
                  disabled={disabled}
                  onClick={onSelectCompact}
                >
                  {t("精选导出")}
                </button>
              ) : null}
            </div>
          ) : null}
          <span className="report-gallery-count">
            {selected && selected.length !== cards.length
              ? t("已选 {selected} / {total} 张", {
                  selected: selected.length,
                  total: cards.length,
                })
              : t("共 {count} 张卡片", { count: cards.length })}
          </span>
        </div>
      </div>

      <div className="report-gallery-scroll">
        <div className={`report-gallery-grid is-aspect-${aspect.replace(":", "-")}`}>
          {cards.map((cardId, index) => {
            const label = wrappedCardLabel(cardId, data);
            const isSelected = selected ? selected.includes(cardId) : true;
            const isCopyingThis =
              activeAction?.cardId === cardId && activeAction.action === "copy";
            const isSavingThis =
              activeAction?.cardId === cardId && activeAction.action === "save";
            const isExportingSvgThis =
              activeAction?.cardId === cardId && activeAction.action === "svg";

            return (
              <section
                key={cardId}
                className={isSelected ? "report-gallery-tile" : "report-gallery-tile is-excluded"}
                data-gallery-card={cardId}
                data-gallery-selected={isSelected ? "true" : "false"}
              >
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
                  {onToggle ? (
                    <label className="report-gallery-tile-title">
                      <input
                        type="checkbox"
                        checked={isSelected}
                        aria-label={t("选择导出「{card}」", { card: label })}
                        disabled={disabled}
                        onChange={() => onToggle(cardId)}
                      />
                      <span className="report-gallery-tile-step">
                        {String(index + 1).padStart(2, "0")}
                      </span>
                      <span>{label}</span>
                    </label>
                  ) : (
                    <span className="report-gallery-tile-title">
                      <span className="report-gallery-tile-step">
                        {String(index + 1).padStart(2, "0")}
                      </span>
                      <span>{label}</span>
                    </span>
                  )}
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
                    {onExportCardSvg ? (
                      <Button
                        aria-label={t("导出「{card}」SVG", { card: label })}
                        disabled={disabled}
                        onClick={() => onExportCardSvg(cardId)}
                      >
                        {isExportingSvgThis ? t("正在导出…") : t("导出 SVG")}
                      </Button>
                    ) : null}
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
