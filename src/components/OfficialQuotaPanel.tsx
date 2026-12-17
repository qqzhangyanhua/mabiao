import { invoke } from "@tauri-apps/api/core";
import { memo, useMemo, useState } from "react";
import { useQuotaRefreshFeedback } from "../hooks/useQuotaRefreshFeedback";
import { Icon } from "../icons";
import { appCopy } from "../lib/appCopy";
import {
  officialQuotaEmptyCopy,
  officialQuotaRefreshHint,
  officialQuotaSettingsAnchor,
  officialQuotaUndetectedNote,
} from "../lib/officialQuotaDisplay";
import { saveOfficialQuotaDisplayMode } from "../lib/officialQuotaConfig";
import { computeOverviewSwitchRecommendations } from "../lib/quotaAccountCards";
import {
  builtinQuotaProviderOf,
  QUOTA_ACCOUNT_PROVIDER_ORDER,
  switchActionLabel,
  type SwitchQuotaAccountDto,
} from "../lib/quotaAccountMeta";
import { quotaDisplayMode, type QuotaDisplayMode } from "../lib/quotaPace";
import type { OfficialQuotaDto } from "../types";
import { EmptyState } from "./EmptyState";
import { OfficialQuotaList } from "./OfficialQuotaList";
import { QuotaAccountAddDialog } from "./QuotaAccountAddDialog";
import { QuotaDisplayModeProvider, QuotaDisplayModeSwitch } from "./QuotaDisplayMode";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";
import { useI18n, t } from "../i18n/index";

export { OfficialQuotaList, OfficialQuotaPlanMark, QuotaFreshnessMark } from "./OfficialQuotaList";

const DEFAULT_STALE_AFTER_MINUTES = 10;

export const OfficialQuotaPanel = memo(function OfficialQuotaPanel({
  data,
  loadError = null,
  onRetryLoad,
  onQuota,
  onError,
  onOpenSettings,
}: {
  data: OfficialQuotaDto | null;
  loadError?: string | null;
  onRetryLoad?: () => void | Promise<void>;
  onQuota: (value: OfficialQuotaDto) => void;
  onError: (error: unknown) => void;
  onOpenSettings?: (anchor: string) => void;
}) {
  useI18n();
  const rows = useMemo(() => data?.rows ?? [], [data?.rows]);
  const undetectedNote = officialQuotaUndetectedNote(data?.undetected ?? []);
  const staleAfterMinutes = data?.stale_after_minutes ?? DEFAULT_STALE_AFTER_MINUTES;
  const [busyProviders, setBusyProviders] = useState<ReadonlySet<string>>(() => new Set());
  const [retryingLoad, setRetryingLoad] = useState(false);
  const [refreshFailedIds, setRefreshFailedIds] = useState<string[]>([]);
  const [addingProvider, setAddingProvider] = useState<string | null>(null);
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [launchingId, setLaunchingId] = useState<string | null>(null);
  const [switchBanner, setSwitchBanner] = useState<SwitchQuotaAccountDto | null>(null);
  const [launchNotice, setLaunchNotice] = useState<string | null>(null);
  const { feedback: refreshFeedback, flash: flashRefreshFeedback } = useQuotaRefreshFeedback();

  const recommendations = useMemo(() => computeOverviewSwitchRecommendations(rows), [rows]);
  const recommendedAccountIds = useMemo(
    () => new Set(recommendations.map((item) => item.recommendedCard.key)),
    [recommendations],
  );

  const defaultAddProvider =
    rows.map((row) => builtinQuotaProviderOf(row)).find((provider) => provider !== null) ??
    QUOTA_ACCOUNT_PROVIDER_ORDER[0];

  function markBusy(provider: string, busy: boolean) {
    setBusyProviders((current) => {
      const next = new Set(current);
      if (busy) {
        next.add(provider);
      } else {
        next.delete(provider);
      }
      return next;
    });
  }

  async function handleRetryLoad() {
    if (retryingLoad) return;
    setRetryingLoad(true);
    try {
      if (onRetryLoad) {
        await onRetryLoad();
      } else {
        onQuota(await invoke<OfficialQuotaDto>("get_official_quota"));
      }
    } catch (error) {
      onError(error);
    } finally {
      setRetryingLoad(false);
    }
  }

  async function refreshProvider(provider: string) {
    markBusy(provider, true);
    try {
      const next = await invoke<OfficialQuotaDto>("refresh_official_quota_provider", { provider });
      onQuota(next);
      const updated = next.rows.find((row) => row.provider === provider);
      flashRefreshFeedback(provider, updated && (updated.error || updated.todo) ? "error" : "ok");
      setRefreshFailedIds((current) =>
        current.filter((id) =>
          next.rows.some((row) => row.provider === id && Boolean(row.error) && !row.todo),
        ),
      );
    } catch (error) {
      flashRefreshFeedback(provider, "error");
      onError(error);
    } finally {
      markBusy(provider, false);
    }
  }

  async function forceRefreshProvider(provider: string) {
    markBusy(provider, true);
    try {
      const next = await invoke<OfficialQuotaDto>("refresh_official_quota_provider_force", {
        provider,
      });
      onQuota(next);
      const updated = next.rows.find((row) => row.provider === provider);
      flashRefreshFeedback(provider, updated && (updated.error || updated.todo) ? "error" : "ok");
      setRefreshFailedIds((current) =>
        current.filter((id) =>
          next.rows.some((row) => row.provider === id && Boolean(row.error) && !row.todo),
        ),
      );
    } catch (error) {
      flashRefreshFeedback(provider, "error");
      onError(error);
    } finally {
      markBusy(provider, false);
    }
  }

  async function setDisplayMode(mode: QuotaDisplayMode) {
    try {
      onQuota(await saveOfficialQuotaDisplayMode(mode));
    } catch (error) {
      onError(error);
    }
  }

  async function refreshAll() {
    const ids = rows.map((row) => row.provider);
    setBusyProviders(new Set(ids));
    setRefreshFailedIds([]);
    try {
      const next = await invoke<OfficialQuotaDto>("refresh_official_quota");
      onQuota(next);
      const failed = next.rows
        .filter((row) => Boolean(row.error) && !row.todo)
        .map((row) => row.provider);
      setRefreshFailedIds(failed);
    } catch (error) {
      onError(error);
    } finally {
      setBusyProviders(new Set());
    }
  }

  async function forceRetryFailed() {
    const targets = refreshFailedIds;
    if (targets.length === 0) return;
    setBusyProviders(new Set(targets));
    try {
      let latest: OfficialQuotaDto | null = null;
      for (const provider of targets) {
        latest = await invoke<OfficialQuotaDto>("refresh_official_quota_provider_force", {
          provider,
        });
        onQuota(latest);
        const updated = latest.rows.find((row) => row.provider === provider);
        flashRefreshFeedback(provider, updated && (updated.error || updated.todo) ? "error" : "ok");
      }
      if (latest) {
        setRefreshFailedIds(
          latest.rows
            .filter((row) => targets.includes(row.provider) && Boolean(row.error) && !row.todo)
            .map((row) => row.provider),
        );
      }
    } catch (error) {
      onError(error);
    } finally {
      setBusyProviders(new Set());
    }
  }

  async function switchAccount(id: string) {
    if (switchingId !== null || launchingId !== null) return;
    setSwitchingId(id);
    setLaunchNotice(null);
    try {
      const outcome = await invoke<SwitchQuotaAccountDto>("switch_quota_account", { id });
      setSwitchBanner(outcome);
      onQuota(outcome.quota);
    } catch (error) {
      onError(error);
    } finally {
      setSwitchingId(null);
    }
  }

  async function launchInstance(id: string) {
    if (switchingId !== null || launchingId !== null) return;
    setLaunchingId(id);
    setSwitchBanner(null);
    try {
      const message = await invoke<string>("launch_quota_account_instance", { id });
      setLaunchNotice(message);
    } catch (error) {
      onError(error);
    } finally {
      setLaunchingId(null);
    }
  }

  async function handleAccountSaved() {
    try {
      onQuota(await invoke<OfficialQuotaDto>("get_official_quota"));
    } catch (error) {
      onError(error);
    }
  }

  const mode = quotaDisplayMode(data?.display_mode);
  return (
    <QuotaDisplayModeProvider mode={mode}>
      <article className="panel official-quota-panel">
        <div className="panel-head">
          <div className="official-quota-heading">
            <h2>{t("官方额度")}</h2>
            <span className="muted">{t("账号级订阅限额，与本机估算窗口不是同一口径")}</span>
            {data ? (
              <span className="muted official-quota-refresh-hint">
                {officialQuotaRefreshHint(staleAfterMinutes)}
              </span>
            ) : null}
          </div>
          <div className="panel-head-actions">
            <QuotaDisplayModeSwitch mode={mode} onChange={(next) => void setDisplayMode(next)} />
            <Button
              variant="accent"
              size="sm"
              className="official-quota-add-btn"
              onClick={() => setAddingProvider(defaultAddProvider)}
            >
              <Icon name="plus" size={13} />
              <span>{t("添加账号")}</span>
            </Button>
            {rows.length > 0 ? (
              <Button
                variant="ghost"
                size="sm"
                disabled={busyProviders.size > 0}
                onClick={() => void refreshAll()}
              >
                {t("全部刷新")}
              </Button>
            ) : null}
          </div>
        </div>
        {recommendations.length > 0 ? (
          <div
            className="quota-recommend-list official-quota-recommend-list"
            role="region"
            aria-label={t("推荐切换账号")}
          >
            {recommendations.map((rec) => {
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
                      disabled={switchingId !== null || launchingId !== null}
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
          <div className="quota-switch-banner official-quota-switch-banner" role="status">
            <span>{appCopy(switchBanner.note)}</span>
            <div className="row-actions">
              {switchBanner.previous_account_id ? (
                <Button
                  size="sm"
                  disabled={switchingId !== null || launchingId !== null}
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
          <div className="quota-switch-banner official-quota-switch-banner" role="status">
            <span>{appCopy(launchNotice)}</span>
            <Button size="sm" onClick={() => setLaunchNotice(null)}>
              {t("关闭")}
            </Button>
          </div>
        ) : null}
        {refreshFailedIds.length > 0 ? (
          <div className="quota-switch-banner official-quota-switch-banner" role="status">
            <span>{t("{v0} 个账号刷新失败或冷却中", { v0: refreshFailedIds.length })}</span>
            <div className="row-actions">
              <Button
                size="sm"
                disabled={busyProviders.size > 0}
                onClick={() => void forceRetryFailed()}
              >
                {t("强制重试失败项")}
              </Button>
              <Button size="sm" onClick={() => setRefreshFailedIds([])}>
                {t("关闭")}
              </Button>
            </div>
          </div>
        ) : null}
        {rows.length === 0 ? (
          !data && loadError ? (
            <EmptyState
              compact
              tone="warn"
              icon="alertTriangle"
              title={t("官方额度加载失败")}
              hint={appCopy(loadError)}
              action={
                <Button
                  variant="accent"
                  size="sm"
                  disabled={retryingLoad}
                  onClick={() => void handleRetryLoad()}
                >
                  {retryingLoad ? t("重新加载中…") : t("重新加载")}
                </Button>
              }
            />
          ) : (
            <EmptyState compact icon="clock" {...officialQuotaEmptyCopy(data)} />
          )
        ) : (
          <>
            <OfficialQuotaList
              summarize
              rows={rows}
              staleAfterMinutes={staleAfterMinutes}
              busyProviders={busyProviders}
              switchingAccountId={switchingId}
              launchingAccountId={launchingId}
              recommendedAccountIds={recommendedAccountIds}
              refreshFeedback={refreshFeedback}
              onRefresh={(provider) => void refreshProvider(provider)}
              onForceRefresh={(provider) => void forceRefreshProvider(provider)}
              onRecoverAccount={(provider) => setAddingProvider(provider)}
              onSwitchAccount={(id) => void switchAccount(id)}
              onLaunchInstance={(id) => void launchInstance(id)}
              onOpenSettings={
                onOpenSettings
                  ? (provider) => onOpenSettings(officialQuotaSettingsAnchor(provider))
                  : undefined
              }
            />
            {undetectedNote ? <p className="panel-note">{undetectedNote}</p> : null}
          </>
        )}
        {addingProvider ? (
          <QuotaAccountAddDialog
            key={addingProvider}
            initialProvider={addingProvider}
            onSaved={handleAccountSaved}
            onClose={() => setAddingProvider(null)}
          />
        ) : null}
      </article>
    </QuotaDisplayModeProvider>
  );
});
