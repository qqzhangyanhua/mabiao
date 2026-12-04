import { invoke } from "@tauri-apps/api/core";
import { memo, useState } from "react";
import {
  officialQuotaEmptyCopy,
  officialQuotaRefreshHint,
  officialQuotaSettingsAnchor,
  officialQuotaUndetectedNote,
} from "../lib/officialQuotaDisplay";
import { saveOfficialQuotaDisplayMode } from "../lib/officialQuotaConfig";
import { quotaDisplayMode, type QuotaDisplayMode } from "../lib/quotaPace";
import type { OfficialQuotaDto } from "../types";
import { EmptyState } from "./EmptyState";
import { OfficialQuotaList } from "./OfficialQuotaList";
import { QuotaDisplayModeProvider, QuotaDisplayModeSwitch } from "./QuotaDisplayMode";
import { Button } from "./ui/Button";
import { useI18n, t } from "../i18n/index";

export { OfficialQuotaList, OfficialQuotaPlanMark, QuotaFreshnessMark } from "./OfficialQuotaList";

const DEFAULT_STALE_AFTER_MINUTES = 10;

export const OfficialQuotaPanel = memo(function OfficialQuotaPanel({
  data,
  onQuota,
  onError,
  onOpenSettings,
}: {
  data: OfficialQuotaDto | null;
  onQuota: (value: OfficialQuotaDto) => void;
  onError: (error: unknown) => void;
  onOpenSettings?: (anchor: string) => void;
}) {
  useI18n();
  const rows = data?.rows ?? [];
  const undetectedNote = officialQuotaUndetectedNote(data?.undetected ?? []);
  const staleAfterMinutes = data?.stale_after_minutes ?? DEFAULT_STALE_AFTER_MINUTES;
  const [busyProviders, setBusyProviders] = useState<ReadonlySet<string>>(() => new Set());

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

  async function refreshProvider(provider: string) {
    markBusy(provider, true);
    try {
      onQuota(await invoke<OfficialQuotaDto>("refresh_official_quota_provider", { provider }));
    } catch (error) {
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
    try {
      onQuota(await invoke<OfficialQuotaDto>("refresh_official_quota"));
    } catch (error) {
      onError(error);
    } finally {
      setBusyProviders(new Set());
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
        {rows.length === 0 ? (
          <EmptyState compact icon="clock" {...officialQuotaEmptyCopy(data)} />
        ) : (
          <>
            <OfficialQuotaList
              summarize
              rows={rows}
              staleAfterMinutes={staleAfterMinutes}
              busyProviders={busyProviders}
              onRefresh={(provider) => void refreshProvider(provider)}
              onOpenSettings={
                onOpenSettings
                  ? (provider) => onOpenSettings(officialQuotaSettingsAnchor(provider))
                  : undefined
              }
            />
            {undetectedNote ? <p className="panel-note">{undetectedNote}</p> : null}
          </>
        )}
      </article>
    </QuotaDisplayModeProvider>
  );
});
