import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import { useTickingNow } from "../hooks/useTickingNow";
import { Icon } from "../icons";
import { humanStatus } from "../lib/format";
import { officialQuotaProviderLabel } from "../lib/overviewLayout";
import {
  buildQuotaAccountCards,
  buildQuotaPlatformFacets,
  filterQuotaAccountCards,
} from "../lib/quotaAccountCards";
import {
  QUOTA_ACCOUNT_PROVIDER_ORDER,
  type QuotaAccountPanelDto,
  type SavedQuotaAccountDto,
} from "../lib/quotaAccountMeta";
import type { OfficialQuotaDto } from "../types";
import { QuotaAccountAddDialog } from "./QuotaAccountAddDialog";
import { QuotaAccountCard, type QuotaCardEditDraft } from "./QuotaAccountCard";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";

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
  const [busy, setBusy] = useState(false);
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

  const cards = useMemo(
    () => buildQuotaAccountCards(quota?.rows ?? [], panel?.accounts ?? []),
    [quota?.rows, panel?.accounts],
  );
  const facets = useMemo(() => buildQuotaPlatformFacets(cards), [cards]);
  const activePlatform =
    platformFilter === "all" || facets.some((facet) => facet.provider === platformFilter)
      ? platformFilter
      : "all";
  const visibleCards = useMemo(
    () => filterQuotaAccountCards(cards, activePlatform, query),
    [cards, activePlatform, query],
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
        title: `选择 ${officialQuotaProviderLabel(provider)} 配置目录`,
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
    <div className="quota-board">
      <div className="quota-board-toolbar">
        <div className="quota-board-search">
          <Icon name="search" size={14} />
          <input
            value={query}
            aria-label="搜索额度账号"
            placeholder="搜索账号、邮箱或平台…"
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <div className="quota-board-actions">
          <Button
            variant="accent"
            disabled={busy}
            onClick={() => setAddingProvider(defaultAddProvider)}
          >
            + 添加账号
          </Button>
          {onRefreshAll ? (
            <Button disabled={busy || refreshingAll} onClick={onRefreshAll}>
              {refreshingAll ? "刷新中…" : "刷新全部"}
            </Button>
          ) : null}
          {onToggleSettingsDrawer ? (
            <Button
              aria-expanded={settingsDrawerOpen}
              onClick={onToggleSettingsDrawer}
            >
              {alertsEnabled ? "告警与 Hook（已开）" : "告警与 Hook"}
            </Button>
          ) : null}
        </div>
      </div>

      <div className="quota-board-facets" role="tablist" aria-label="按平台筛选账号">
        <button
          type="button"
          role="tab"
          aria-selected={activePlatform === "all"}
          className={activePlatform === "all" ? "quota-facet-pill is-active" : "quota-facet-pill"}
          onClick={() => setPlatformFilter("all")}
        >
          <span>全部</span>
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
              <span>{facet.label}</span>
              <span className="quota-facet-count">{facet.count}</span>
            </button>
          );
        })}
        <button
          type="button"
          className="quota-facet-pill"
          aria-label={
            activePlatform === "all"
              ? "添加新平台账号"
              : `添加 ${officialQuotaProviderLabel(activePlatform)} 账号`
          }
          title={
            activePlatform === "all"
              ? "添加新账号"
              : `添加 ${officialQuotaProviderLabel(activePlatform)} 账号`
          }
          disabled={busy}
          onClick={() => setAddingProvider(defaultAddProvider)}
        >
          +
        </button>
      </div>

      {error ? <p className="panel-note tone-danger">{error}</p> : null}

      {cards.length === 0 ? (
        <div className="quota-card-empty">
          还没有检测到本机或已添加的额度账号，点击「+ 添加账号」通过浏览器授权、文件或 JSON 快速添加。
        </div>
      ) : visibleCards.length === 0 ? (
        <div className="quota-card-empty">
          <span>没有匹配当前筛选条件的账号。</span>
          <Button
            size="sm"
            onClick={() => {
              setQuery("");
              setPlatformFilter("all");
            }}
          >
            清除筛选
          </Button>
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
                busy={busy}
                refreshing={card.refreshTarget !== null && refreshingCards.has(card.refreshTarget)}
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
                ? "+ 添加账号"
                : `+ 添加 ${officialQuotaProviderLabel(activePlatform)} 账号`}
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
  );
}
