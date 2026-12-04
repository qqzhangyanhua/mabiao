import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTickingNow } from "../hooks/useTickingNow";
import { Icon } from "../icons";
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
import { QuotaDisplayModeProvider } from "./QuotaDisplayMode";
import { QuotaAccountCard, type QuotaCardEditDraft } from "./QuotaAccountCard";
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
      onQuota(
        await invoke<OfficialQuotaDto>("refresh_official_quota_provider_force", {
          provider: target,
        }),
      );
    } catch (cause) {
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
      <div className="quota-board-toolbar">
        <div className="quota-board-search">
          <Icon name="search" size={14} />
          <input
            value={query}
            aria-label={t("搜索额度账号")}
            placeholder={t("搜索账号、邮箱或平台…")}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <select
          className="quota-board-sort"
          aria-label={t("排序方式")}
          value={sortBy}
          onChange={(event) => setSortBy(event.target.value as QuotaCardSortMode)}
        >
          <option value="default">{t("默认排序")}</option>
          <option value="headroom_desc">{t("剩余额度最充裕")}</option>
          <option value="used_desc">{t("已用比例最高")}</option>
          <option value="reset_asc">{t("最快重置优先")}</option>
        </select>
        <div className="quota-board-actions">
          <Button
            variant="accent"
            disabled={busy}
            onClick={() => setAddingProvider(defaultAddProvider)}
          >
            {t("+ 添加账号")}</Button>
          {onRefreshAll ? (
            <Button disabled={busy || refreshingAll} onClick={onRefreshAll}>
              {refreshingAll ? t("刷新中…") : t("刷新全部")}
            </Button>
          ) : null}
          {onToggleSettingsDrawer ? (
            <Button
              aria-expanded={settingsDrawerOpen}
              onClick={onToggleSettingsDrawer}
            >
              {alertsEnabled ? t("告警与 Hook（已开）") : t("告警与 Hook")}
            </Button>
          ) : null}
        </div>
      </div>

      <div className="quota-board-facets" role="tablist" aria-label={t("按平台筛选账号")}>
        <button
          type="button"
          role="tab"
          aria-selected={activePlatform === "all"}
          className={activePlatform === "all" ? "quota-facet-pill is-active" : "quota-facet-pill"}
          onClick={() => setPlatformFilter("all")}
        >
          <span>{t("全部")}</span>
          <span className="quota-facet-count">{cards.length}</span>
        </button>
        {facets.map((facet) => {
          const active = activePlatform === facet.provider;
          return (
            <button
              key={facet.provider}
              type="button"
              role="tab"
              aria-selected={active}
              className={active ? "quota-facet-pill is-active" : "quota-facet-pill"}
              onClick={() => setPlatformFilter(facet.provider)}
            >
              <SourceIcon source={facet.provider} size={13} />
              <span>{t(facet.label)}</span>
              <span className="quota-facet-count">{facet.count}</span>
            </button>
          );
        })}
        <button
          type="button"
          className="quota-facet-pill"
          aria-label={
            activePlatform === "all"
              ? t("添加新平台账号")
              : t("添加 {v0} 账号", { v0: officialQuotaProviderLabel(activePlatform) })
          }
          title={
            activePlatform === "all"
              ? t("添加新账号")
              : t("添加 {v0} 账号", { v0: officialQuotaProviderLabel(activePlatform) })
          }
          disabled={busy}
          onClick={() => setAddingProvider(defaultAddProvider)}
        >
          +
        </button>
      </div>

      {visibleRecommendations.length > 0 ? (
        <div className="quota-recommend-list" role="region" aria-label={t("推荐切换账号")}>
          {visibleRecommendations.map((rec) => {
            const targetId = rec.recommendedCard.account?.id;
            const currentSummary =
              rec.currentRemaining != null
                ? t("当前「{v0}」剩余 {v1}%", { v0: rec.currentCard.title, v1: rec.currentRemaining.toFixed(0) })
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
                {t("切回上一个")}</Button>
            ) : null}
            <Button size="sm" onClick={() => setSwitchBanner(null)}>
              {t("知道了")}</Button>
          </div>
        </div>
      ) : null}

      {launchNotice ? (
        <div className="quota-switch-banner" role="status">
          <span>{launchNotice}</span>
          <Button size="sm" onClick={() => setLaunchNotice(null)}>
            {t("关闭")}</Button>
        </div>
      ) : null}

      {error ? <p className="panel-note tone-danger">{error}</p> : null}

      {cards.length === 0 ? (
        <div className="quota-card-empty">
          {t("还没有检测到本机或已添加的额度账号，点击「+ 添加账号」通过浏览器授权、文件或 JSON 快速添加。")}</div>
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
            {t("清除筛选")}</Button>
        </div>
      ) : (
        <div className="quota-card-grid">
          {visibleCards.map((card) => {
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
                switching={acct !== null && switchingId === acct.id}
                recommended={recommendedCardKeys.has(card.key)}
                copiedLaunch={copiedLaunchId === card.key}
                editing={isEditing}
                pendingDelete={acct !== null && pendingDeleteId === acct.id}
                draft={isEditing ? draft : null}
                onDraftChange={setDraft}
                onStartEdit={() => {
                  if (!acct) return;
                  setPendingDeleteId(null);
                  setDraft({
                    id: acct.id,
                    name: acct.name,
                    provider: acct.provider,
                    dir: acct.profile_dir ?? "",
                  });
                }}
                onCancelEdit={() => setDraft(null)}
                onSaveEdit={() => {
                  if (!acct || !draft) return;
                  if (acct.source === "profile_dir") {
                    saveProfile({
                      id: acct.id,
                      provider: draft.provider,
                      name: draft.name,
                      profile_dir: draft.dir,
                    });
                    return;
                  }
                  save({ id: acct.id, name: draft.name, enabled: null });
                }}
                onBrowseDraftDir={() => void browseDraftDir()}
                onToggleEnabled={() => {
                  if (!acct) return;
                  save({ id: acct.id, name: null, enabled: !acct.enabled });
                }}
                onRefreshCard={() => {
                  if (card.refreshTarget) {
                    void refreshCard(card.refreshTarget);
                  }
                }}
                onSwitchAccount={acct ? () => void switchAccount(acct.id) : undefined}
                onLaunchInstance={acct ? () => void launchInstance(acct.id) : undefined}
                onCopyLaunchCommand={card.profileDir ? () => void copyLaunchCommand(card) : undefined}
                onRequestDelete={() => {
                  if (!acct) return;
                  setDraft(null);
                  setPendingDeleteId(acct.id);
                }}
                onCancelDelete={() => setPendingDeleteId(null)}
                onConfirmDelete={() => {
                  if (acct) remove(acct.id);
                }}
                onSaveBuiltinLocal={() => saveBuiltinLocal(card.provider)}
                onReauthorize={() => setAddingProvider(card.provider)}
              />
            );
          })}
          <button
            type="button"
            className="quota-card-add-tile"
            disabled={busy}
            onClick={() => setAddingProvider(defaultAddProvider)}
          >
            <span>
              {activePlatform === "all"
                ? t("+ 添加账号")
                : t("+ 添加 {v0} 账号", { v0: officialQuotaProviderLabel(activePlatform) })}
            </span>
          </button>
        </div>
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
