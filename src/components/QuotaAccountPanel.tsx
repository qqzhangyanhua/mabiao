import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { useQuotaRefreshFeedback } from "../hooks/useQuotaRefreshFeedback";
import { useTickingNow } from "../hooks/useTickingNow";
import { humanStatus } from "../lib/format";
import { officialQuotaProviderLabel } from "../lib/overviewLayout";
import {
  buildQuotaAccountCards,
  buildQuotaPlatformFacets,
  computeSwitchRecommendations,
  filterQuotaAccountCards,
  sortQuotaAccountCards,
  type QuotaCardItem,
  type QuotaCardSortMode,
} from "../lib/quotaAccountCards";
import {
  isolatedLaunchCommand,
  QUOTA_ACCOUNT_PROVIDER_ORDER,
  switchActionLabel,
  type QuotaAccountPanelDto,
  type SavedQuotaAccountDto,
  type SwitchQuotaAccountDto,
} from "../lib/quotaAccountMeta";
import type { OfficialQuotaDto } from "../types";
import { QuotaAccountAddDialog } from "./QuotaAccountAddDialog";
import { QuotaAccountToolbar } from "./QuotaAccountToolbar";
import { QuotaDisplayModeProvider } from "./QuotaDisplayMode";
import { QuotaAccountCardGrid } from "./QuotaAccountCardGrid";
import { type QuotaCardEditDraft } from "./QuotaAccountCard";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

type SaveQuotaAccount = {
  id: string;
  name: string | null;
  enabled: boolean | null;
};
type SaveProfileDirAccount = {
  id: string | null;
  provider: string;
  name: string;
  profile_dir: string;
};

const DEFAULT_STALE_AFTER_MINUTES = 10;

/**
 * 统一的多账号配额卡片看板：
 * 顶栏提供搜索、平台胶囊筛选与「+ 添加账号」，主体以多列卡片直接呈现每个账号的
 * 套餐、当前状态、各额度窗口进度条与单卡操作；添加/授权收进按需弹窗。
 */
export function QuotaAccountPanel({
  quota,
  onQuota,
  onRefreshAll,
  refreshingAll = false,
  alertsEnabled = false,
  settingsDrawerOpen = false,
  onToggleSettingsDrawer,
}: {
  quota?: OfficialQuotaDto | null;
  onQuota: (value: OfficialQuotaDto) => void;
  onRefreshAll?: () => void;
  refreshingAll?: boolean;
  alertsEnabled?: boolean;
  settingsDrawerOpen?: boolean;
  onToggleSettingsDrawer?: () => void;
}) {
  const [panel, setPanel] = useState<QuotaAccountPanelDto | null>(null);
  const [addingProvider, setAddingProvider] = useState<string | null>(null);
  const [platformFilter, setPlatformFilter] = useState<string>("all");
  const [query, setQuery] = useState("");
  const [sortBy, setSortBy] = useState<QuotaCardSortMode>("default");
  const [busy, setBusy] = useState(false);
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [switchBanner, setSwitchBanner] = useState<SwitchQuotaAccountDto | null>(null);
  const [launchNotice, setLaunchNotice] = useState<string | null>(null);
  const [copiedLaunchId, setCopiedLaunchId] = useState<string | null>(null);
  const copiedTimerRef = useRef<number | null>(null);
  const [refreshingCards, setRefreshingCards] = useState<ReadonlySet<string>>(() => new Set());
  const { feedback: refreshFeedback, flash: flashRefreshFeedback } = useQuotaRefreshFeedback();
  const [error, setError] = useState<string | null>(null);
  const [pendingDeleteId, setPendingDeleteId] = useState<string | null>(null);
  const [draft, setDraft] = useState<QuotaCardEditDraft | null>(null);
  const nowMs = useTickingNow();

  useEffect(() => {
    void invoke<QuotaAccountPanelDto>("list_quota_accounts")
      .then(setPanel)
      .catch((cause: unknown) => setError(humanStatus(cause)));
  }, []);

  useEffect(() => {
    return () => {
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
    };
  }, []);

  const cards = useMemo(
    () => buildQuotaAccountCards(quota?.rows ?? [], panel?.accounts ?? []),
    [quota?.rows, panel?.accounts],
  );
  const facets = useMemo(() => buildQuotaPlatformFacets(cards), [cards]);
  const activePlatform =
    platformFilter === "all" || facets.some((facet) => facet.provider === platformFilter)
      ? platformFilter
      : "all";
  const recommendations = useMemo(() => computeSwitchRecommendations(cards), [cards]);
  const visibleRecommendations = useMemo(
    () =>
      activePlatform === "all"
        ? recommendations
        : recommendations.filter((item) => item.provider === activePlatform),
    [recommendations, activePlatform],
  );
  const recommendedCardKeys = useMemo(
    () => new Set(recommendations.map((item) => item.recommendedCard.key)),
    [recommendations],
  );
  const visibleCards = useMemo(
    () => sortQuotaAccountCards(filterQuotaAccountCards(cards, activePlatform, query), sortBy),
    [cards, activePlatform, query, sortBy],
  );
  const staleAfterMinutes = quota?.stale_after_minutes ?? DEFAULT_STALE_AFTER_MINUTES;
  const defaultAddProvider =
    activePlatform !== "all" ? activePlatform : QUOTA_ACCOUNT_PROVIDER_ORDER[0];

  async function reload(next: QuotaAccountPanelDto) {
    setPanel(next);
    setPendingDeleteId(null);
    setDraft(null);
    onQuota(await invoke<OfficialQuotaDto>("get_official_quota"));
  }

  async function run(action: () => Promise<QuotaAccountPanelDto>) {
    setBusy(true);
    setError(null);
    try {
      await reload(await action());
    } catch (cause) {
      setError(humanStatus(cause));
    } finally {
      setBusy(false);
    }
  }

  function save(request: SaveQuotaAccount) {
    void run(async () => {
      const saved = await invoke<SavedQuotaAccountDto>("save_quota_account", { request });
      return saved.panel;
    });
  }

  function saveProfile(request: SaveProfileDirAccount) {
    void run(async () => {
      const saved = await invoke<SavedQuotaAccountDto>("save_profile_dir_account", { request });
      return saved.panel;
    });
  }

  function saveBuiltinLocal(provider: string) {
    void run(async () => {
      const saved = await invoke<SavedQuotaAccountDto>("import_local_quota_account", {
        provider,
        name: null,
      });
      return saved.panel;
    });
  }

  function remove(id: string) {
    void run(() => invoke<QuotaAccountPanelDto>("delete_quota_account", { id }));
  }

  async function switchAccount(id: string) {
    if (switchingId !== null) return;
    setSwitchingId(id);
    setError(null);
    setLaunchNotice(null);
    try {
      const outcome = await invoke<SwitchQuotaAccountDto>("switch_quota_account", { id });
      setPanel(outcome.panel);
      setPendingDeleteId(null);
      setDraft(null);
      setSwitchBanner(outcome);
      onQuota(outcome.quota);
    } catch (cause) {
      setError(humanStatus(cause));
    } finally {
      setSwitchingId(null);
    }
  }

  async function launchInstance(id: string) {
    setBusy(true);
    setError(null);
    setSwitchBanner(null);
    try {
      const message = await invoke<string>("launch_quota_account_instance", { id });
      setLaunchNotice(message);
    } catch (cause) {
      setError(humanStatus(cause));
    } finally {
      setBusy(false);
    }
  }

  async function copyLaunchCommand(card: QuotaCardItem) {
    if (!card.profileDir) return;
    const command = isolatedLaunchCommand(card.provider, card.profileDir);
    if (!command) return;
    setError(null);
    try {
      await navigator.clipboard.writeText(command);
      setCopiedLaunchId(card.key);
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
      copiedTimerRef.current = window.setTimeout(() => {
        setCopiedLaunchId(null);
        copiedTimerRef.current = null;
      }, 2000);
    } catch (cause) {
      setError(humanStatus(cause));
    }
  }

  async function refreshCard(target: string) {
    if (refreshingCards.has(target)) return;
    setRefreshingCards((prev) => {
      const next = new Set(prev);
      next.add(target);
      return next;
    });
    setError(null);
    try {
      const next = await invoke<OfficialQuotaDto>("refresh_official_quota_provider_force", {
        provider: target,
      });
      onQuota(next);
      const updated = next.rows.find((row) => row.provider === target);
      flashRefreshFeedback(target, updated && (updated.error || updated.todo) ? "error" : "ok");
    } catch (cause) {
      flashRefreshFeedback(target, "error");
      setError(humanStatus(cause));
    } finally {
      setRefreshingCards((prev) => {
        if (!prev.has(target)) return prev;
        const next = new Set(prev);
        next.delete(target);
        return next;
      });
    }
  }

  async function browseDraftDir() {
    if (!draft) return;
    const targetId = draft.id;
    const provider = draft.provider;
    setBusy(true);
    setError(null);
    try {
      const picked = await invoke<string | null>("pick_directory", {
        title: t("选择 {v0} 配置目录", { v0: officialQuotaProviderLabel(provider) }),
      });
      if (picked) {
        setDraft((current) =>
          current && current.id === targetId ? { ...current, dir: picked } : current,
        );
      }
    } catch (cause) {
      setError(humanStatus(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <QuotaDisplayModeProvider mode={quota?.display_mode}>
      <div className="quota-board">
        <QuotaAccountToolbar
          query={query}
          sortBy={sortBy}
          busy={busy}
          refreshingAll={refreshingAll}
          alertsEnabled={alertsEnabled}
          settingsDrawerOpen={settingsDrawerOpen}
          facets={facets}
          activePlatform={activePlatform}
          cardCount={cards.length}
          onQuery={setQuery}
          onSort={setSortBy}
          onPlatform={setPlatformFilter}
          onAdd={() => setAddingProvider(defaultAddProvider)}
          onRefreshAll={onRefreshAll}
          onToggleSettingsDrawer={onToggleSettingsDrawer}
        />

        {visibleRecommendations.length > 0 ? (
          <div className="quota-recommend-list" role="region" aria-label={t("推荐切换账号")}>
            {visibleRecommendations.map((rec) => {
              const targetId = rec.recommendedCard.account?.id;
              const currentSummary =
                rec.currentRemaining != null
                  ? t("当前「{v0}」剩余 {v1}%", {
                      v0: rec.currentCard.title,
                      v1: rec.currentRemaining.toFixed(0),
                    })
                  : t("当前「{v0}」取数异常", { v0: rec.currentCard.title });
              return (
                <div className="quota-recommend-banner" key={rec.provider}>
                  <div className="quota-recommend-copy">
                    <SourceIcon source={rec.provider} size={14} />
                    <span>
                      <strong>{rec.providerLabel}</strong>
                      {t("：")}
                      {currentSummary}
                      {t("，建议切到「")}
                      <strong>{rec.recommendedCard.title}</strong>
                      {t("」（剩余 {v0}%）", { v0: rec.recommendedRemaining.toFixed(0) })}
                    </span>
                  </div>
                  {targetId ? (
                    <Button
                      size="sm"
                      variant="accent"
                      disabled={busy || switchingId !== null}
                      onClick={() => {
                        if (rec.actionKind === "switch") {
                          void switchAccount(targetId);
                        } else {
                          void launchInstance(targetId);
                        }
                      }}
                    >
                      {switchingId === targetId
                        ? t("切换中…")
                        : rec.actionKind === "switch"
                          ? switchActionLabel(rec.provider)
                          : t("启动隔离实例")}
                    </Button>
                  ) : null}
                </div>
              );
            })}
          </div>
        ) : null}

        {switchBanner ? (
          <div className="quota-switch-banner" role="status">
            <span>{t(switchBanner.note)}</span>
            <div className="row-actions">
              {switchBanner.previous_account_id ? (
                <Button
                  size="sm"
                  disabled={busy || switchingId !== null}
                  onClick={() => {
                    if (switchBanner.previous_account_id) {
                      void switchAccount(switchBanner.previous_account_id);
                    }
                  }}
                >
                  {t("切回上一个")}
                </Button>
              ) : null}
              <Button size="sm" onClick={() => setSwitchBanner(null)}>
                {t("知道了")}
              </Button>
            </div>
          </div>
        ) : null}

        {launchNotice ? (
          <div className="quota-switch-banner" role="status">
            <span>{launchNotice}</span>
            <Button size="sm" onClick={() => setLaunchNotice(null)}>
              {t("关闭")}
            </Button>
          </div>
        ) : null}

        {error ? <p className="panel-note tone-danger">{error}</p> : null}

        {cards.length === 0 ? (
          <div className="quota-card-empty">
            {t(
              "还没有检测到本机或已添加的额度账号，点击「+ 添加账号」通过浏览器授权、文件或 JSON 快速添加。",
            )}
          </div>
        ) : visibleCards.length === 0 ? (
          <div className="quota-card-empty">
            <span>{t("没有匹配当前筛选条件的账号。")}</span>
            <Button
              size="sm"
              onClick={() => {
                setQuery("");
                setPlatformFilter("all");
              }}
            >
              {t("清除筛选")}
            </Button>
          </div>
        ) : (
          <QuotaAccountCardGrid
            cards={visibleCards}
            activePlatform={activePlatform}
            staleAfterMinutes={staleAfterMinutes}
            nowMs={nowMs}
            busy={busy}
            switchingId={switchingId}
            refreshingCards={refreshingCards}
            refreshFeedback={refreshFeedback}
            recommendedCardKeys={recommendedCardKeys}
            copiedLaunchId={copiedLaunchId}
            pendingDeleteId={pendingDeleteId}
            draft={draft}
            onDraftChange={setDraft}
            onSaveAccount={save}
            onSaveProfile={saveProfile}
            onBrowseDraftDir={() => void browseDraftDir()}
            onRefreshCard={(target) => void refreshCard(target)}
            onSwitchAccount={(id) => void switchAccount(id)}
            onLaunchInstance={(id) => void launchInstance(id)}
            onCopyLaunchCommand={(card) => void copyLaunchCommand(card)}
            onDelete={remove}
            onPendingDelete={setPendingDeleteId}
            onSaveBuiltinLocal={saveBuiltinLocal}
            onReauthorize={setAddingProvider}
            onAdd={() => setAddingProvider(defaultAddProvider)}
          />
        )}

        {addingProvider ? (
          <QuotaAccountAddDialog
            key={addingProvider}
            initialProvider={addingProvider}
            onSaved={reload}
            onClose={() => setAddingProvider(null)}
          />
        ) : null}
      </div>
    </QuotaDisplayModeProvider>
  );
}
