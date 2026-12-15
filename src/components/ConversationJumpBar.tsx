import { Icon } from "../icons";
import { formatTurnPosition } from "../lib/conversationTurnNav";
import type { ConversationJumpBarProps } from "./type";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function ConversationJumpBar({
  atTop,
  atBottom,
  unseenCount,
  onJumpTop,
  onJumpBottom,
  turnNav,
}: ConversationJumpBarProps) {
  const showBottom = !atBottom || unseenCount > 0;
  const showTurns = Boolean(turnNav && turnNav.enabled && turnNav.totalTurns > 1);
  const bottomLabel = unseenCount > 0 ? t("新增 {v0} 条事件，回到底部", { v0: unseenCount }) : t("回到底部");
  const turnPos = turnNav ? formatTurnPosition(turnNav.activeTurnIndex, turnNav.totalTurns) : "";

  return (
    <div className="conversation-jump-bar" aria-live="polite">
      {showTurns && turnNav ? (
        <div
          className="conversation-jump-turns"
          role="group"
          aria-label={t("悬浮轮次导航")}
        >
          <Button
            variant="icon"
            size="sm"
            className="conversation-jump-turn"
            aria-label={t("上一轮")}
            title={t("上一轮")}
            disabled={!turnNav.canPrev}
            onClick={turnNav.onPrev}
          >
            <Icon name="chevron" size={12} className="conversation-turn-prev-icon" />
          </Button>
          <span
            className="conversation-jump-turn-count"
            title={t("第 {v0} 轮（人类提问）", { v0: turnPos })}
          >
            {t("轮次 {v0}", { v0: turnPos })}
          </span>
          <Button
            variant="icon"
            size="sm"
            className="conversation-jump-turn"
            aria-label={t("下一轮")}
            title={t("下一轮")}
            disabled={!turnNav.canNext}
            onClick={turnNav.onNext}
          >
            <Icon name="chevron" size={12} className="conversation-turn-next-icon" />
          </Button>
        </div>
      ) : null}
      {atTop ? null : (
        <Button
          size="sm"
          className="conversation-jump conversation-jump-top"
          aria-label={t("回到顶部")}
          onClick={onJumpTop}
        >
          <span className="conversation-jump-glyph" aria-hidden>
            <Icon name="chevron" size={12} className="conversation-top-icon" />
          </span>
          {t("顶部")}</Button>
      )}
      {showBottom ? (
        <Button
          size="sm"
          className={[
            "conversation-jump",
            "conversation-jump-bottom",
            unseenCount > 0 ? "has-unseen" : "",
          ]
            .filter(Boolean)
            .join(" ")}
          aria-label={bottomLabel}
          onClick={onJumpBottom}
        >
          <span className="conversation-jump-glyph" aria-hidden>
            <Icon name="chevron" size={12} className="conversation-follow-icon" />
          </span>
          {t("底部")}{unseenCount > 0 ? <span className="conversation-jump-count">{unseenCount}</span> : null}
        </Button>
      ) : null}
    </div>
  );
}
