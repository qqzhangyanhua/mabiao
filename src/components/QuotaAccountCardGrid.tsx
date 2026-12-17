import { officialQuotaProviderLabel } from "../lib/overviewLayout";
import type { QuotaCardItem } from "../lib/quotaAccountCards";
import { groupQuotaCards } from "../lib/quotaSummary";
import { QuotaAccountCard, type QuotaCardEditDraft } from "./QuotaAccountCard";
import { QuotaSummaryBar } from "./QuotaSummaryBar";
import type { QuotaRefreshFeedback } from "./type";
import { t } from "../i18n/index";

export function QuotaAccountCardGrid({
  cards,
  activePlatform,
  staleAfterMinutes,
  nowMs,
  busy,
  switchingId,
  refreshingCards,
  refreshFeedback,
  recommendedCardKeys,
  copiedLaunchId,
  pendingDeleteId,
  draft,
  onDraftChange,
  onSaveAccount,
  onSaveProfile,
  onBrowseDraftDir,
  onRefreshCard,
  onSwitchAccount,
  onLaunchInstance,
  onCopyLaunchCommand,
  onDelete,
  onPendingDelete,
  onSaveBuiltinLocal,
  onReauthorize,
  onAdd,
}: {
  cards: readonly QuotaCardItem[];
  activePlatform: string;
  staleAfterMinutes: number;
  nowMs: number;
  busy: boolean;
  switchingId: string | null;
  refreshingCards: ReadonlySet<string>;
  refreshFeedback?: Readonly<Record<string, QuotaRefreshFeedback>>;
  recommendedCardKeys: ReadonlySet<string>;
  copiedLaunchId: string | null;
  pendingDeleteId: string | null;
  draft: QuotaCardEditDraft | null;
  onDraftChange: (draft: QuotaCardEditDraft | null) => void;
  onSaveAccount: (request: { id: string; name: string | null; enabled: boolean | null }) => void;
  onSaveProfile: (request: {
    id: string | null;
    provider: string;
    name: string;
    profile_dir: string;
  }) => void;
  onBrowseDraftDir: () => void;
  onRefreshCard: (target: string) => void;
  onSwitchAccount: (id: string) => void;
  onLaunchInstance: (id: string) => void;
  onCopyLaunchCommand: (card: QuotaCardItem) => void;
  onDelete: (id: string) => void;
  onPendingDelete: (id: string | null) => void;
  onSaveBuiltinLocal: (provider: string) => void;
  onReauthorize: (provider: string) => void;
  onAdd: () => void;
}) {
  return (
    <div className="quota-card-grid">
      {groupQuotaCards(cards).flatMap((group) => [
        group.summary ? (
          <QuotaSummaryBar
            key={`summary:${group.provider}`}
            className="quota-summary-span"
            summary={group.summary}
            surface="board"
          />
        ) : null,
        ...group.cards.map((card) => {
          const acct = card.account;
          const isEditing = acct !== null && draft?.id === acct.id;
          return (
            <QuotaAccountCard
              key={card.key}
              card={card}
              staleAfterMinutes={staleAfterMinutes}
              nowMs={nowMs}
              busy={busy || switchingId !== null}
              refreshing={card.refreshTarget !== null && refreshingCards.has(card.refreshTarget)}
              refreshFeedback={
                card.refreshTarget !== null ? refreshFeedback?.[card.refreshTarget] : undefined
              }
              switching={acct !== null && switchingId === acct.id}
              recommended={recommendedCardKeys.has(card.key)}
              copiedLaunch={copiedLaunchId === card.key}
              editing={isEditing}
              pendingDelete={acct !== null && pendingDeleteId === acct.id}
              draft={isEditing ? draft : null}
              onDraftChange={onDraftChange}
              onStartEdit={() => {
                if (!acct) return;
                onPendingDelete(null);
                onDraftChange({
                  id: acct.id,
                  name: acct.name,
                  provider: acct.provider,
                  dir: acct.profile_dir ?? "",
                });
              }}
              onCancelEdit={() => onDraftChange(null)}
              onSaveEdit={() => {
                if (!acct || !draft) return;
                if (acct.source === "profile_dir") {
                  onSaveProfile({
                    id: acct.id,
                    provider: draft.provider,
                    name: draft.name,
                    profile_dir: draft.dir,
                  });
                  return;
                }
                onSaveAccount({ id: acct.id, name: draft.name, enabled: null });
              }}
              onBrowseDraftDir={onBrowseDraftDir}
              onToggleEnabled={() => {
                if (!acct) return;
                onSaveAccount({ id: acct.id, name: null, enabled: !acct.enabled });
              }}
              onRefreshCard={() => {
                if (card.refreshTarget) onRefreshCard(card.refreshTarget);
              }}
              onSwitchAccount={acct ? () => onSwitchAccount(acct.id) : undefined}
              onLaunchInstance={acct ? () => onLaunchInstance(acct.id) : undefined}
              onCopyLaunchCommand={card.profileDir ? () => onCopyLaunchCommand(card) : undefined}
              onRequestDelete={() => {
                if (!acct) return;
                onDraftChange(null);
                onPendingDelete(acct.id);
              }}
              onCancelDelete={() => onPendingDelete(null)}
              onConfirmDelete={() => {
                if (acct) onDelete(acct.id);
              }}
              onSaveBuiltinLocal={() => onSaveBuiltinLocal(card.provider)}
              onReauthorize={() => onReauthorize(card.provider)}
            />
          );
        }),
      ])}
      <button type="button" className="quota-card-add-tile" disabled={busy} onClick={onAdd}>
        <span>
          {activePlatform === "all"
            ? t("+ 添加账号")
            : t("+ 添加 {v0} 账号", { v0: officialQuotaProviderLabel(activePlatform) })}
        </span>
      </button>
    </div>
  );
}
