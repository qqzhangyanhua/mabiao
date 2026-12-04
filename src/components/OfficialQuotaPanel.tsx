import { invoke } from "@tauri-apps/api/core";
import { memo, useState, type PointerEvent } from "react";
import { useTickingNow } from "../hooks/useTickingNow";
import { useTrayQuotaArrange } from "../hooks/useTrayQuotaArrange";
import { Icon } from "../icons";
import {
  officialQuotaAgeLabel,
  officialQuotaEmptyCopy,
  officialQuotaFreshnessTitle,
  officialQuotaNotice,
  officialQuotaPlanClass,
  officialQuotaRefreshHint,
  officialQuotaRowTitle,
  officialQuotaRowTone,
  officialQuotaSettingsAnchor,
  officialQuotaStatusLabel,
  officialQuotaUndetectedNote,
} from "../lib/officialQuotaDisplay";
import { officialQuotaAttributionId } from "../lib/overviewLayout";
import { saveOfficialQuotaDisplayMode } from "../lib/officialQuotaConfig";
import { quotaDisplayMode, type QuotaDisplayMode } from "../lib/quotaPace";
import { trayQuotaRowSummary } from "../lib/trayQuotaLayout";
import type { OfficialQuotaDto, OfficialQuotaRow } from "../types";
import { EmptyState } from "./EmptyState";
import { OfficialQuotaWindows } from "./OfficialQuotaWindows";
import { QuotaDisplayModeProvider, QuotaDisplayModeSwitch, useQuotaDisplayMode } from "./QuotaDisplayMode";
import { SourceLabel } from "./SourceIcon";
import type { OfficialQuotaListProps } from "./type";
import { Button } from "./ui/Button";
import { useI18n, t } from "../i18n/index";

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
}) { useI18n();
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

export function OfficialQuotaList({
  rows,
  staleAfterMinutes = DEFAULT_STALE_AFTER_MINUTES,
  compactReset = false,
  arrangeable = false,
  busyProvider,
  busyProviders,
  onRefresh,
  onOpenSettings,
  onArrange,
}: OfficialQuotaListProps) {
  const nowMs = useTickingNow();
  const arrange = useTrayQuotaArrange(rows, arrangeable, onArrange);
  return (
    <ul
      className={
        arrangeable
          ? arrange.dragging
            ? "official-quota-list is-arrangeable is-reordering"
            : "official-quota-list is-arrangeable"
          : "official-quota-list"
      }
    >
      {arrange.visible.map((row) => (
        <QuotaRow
          key={row.provider}
          row={row}
          staleAfterMinutes={staleAfterMinutes}
          compactReset={compactReset}
          nowMs={nowMs}
          busy={busyProviders?.has(row.provider) === true || busyProvider === row.provider}
          disabled={busyProviders?.has(row.provider) === true || busyProvider === row.provider}
          onRefresh={onRefresh ? () => onRefresh(row.provider) : undefined}
          onOpenSettings={onOpenSettings ? () => onOpenSettings(row.provider) : undefined}
          arrangeable={arrangeable}
          open={!arrangeable || !arrange.isCollapsed(row.provider)}
          dragging={arrange.dragging === row.provider}
          dropTarget={arrange.dropTarget === row.provider}
          onToggle={() => arrange.toggle(row.provider)}
          onLayoutChange={onArrange}
          onPointerDown={(event) => arrange.beginDrag(row.provider, event.clientY)}
        />
      ))}
    </ul>
  );
}

export function QuotaFreshnessMark({
  row,
  staleAfterMinutes,
  nowMs,
}: {
  row: Pick<OfficialQuotaRow, "freshness" | "captured_at" | "error" | "windows">;
  staleAfterMinutes: number;
  nowMs: number;
}) {
  const age = officialQuotaAgeLabel(row.captured_at, nowMs);
  return (
    <em
      className="official-quota-freshness"
      title={officialQuotaFreshnessTitle(
        row.freshness,
        row.captured_at,
        staleAfterMinutes,
        row.error,
        row.windows.length > 0,
      )}
    >
      <span>{officialQuotaStatusLabel(row)}</span>
      {age ? <span className="official-quota-age">{age}</span> : null}
    </em>
  );
}

function QuotaRow({
  row,
  staleAfterMinutes,
  compactReset,
  nowMs,
  busy,
  disabled,
  onRefresh,
  onOpenSettings,
  arrangeable,
  open,
  dragging,
  dropTarget,
  onToggle,
  onLayoutChange,
  onPointerDown,
}: {
  row: OfficialQuotaRow;
  staleAfterMinutes: number;
  compactReset: boolean;
  nowMs: number;
  busy: boolean;
  disabled: boolean;
  onRefresh?: () => void;
  onOpenSettings?: () => void;
  arrangeable: boolean;
  open: boolean;
  dragging: boolean;
  dropTarget: boolean;
  onToggle: () => void;
  onLayoutChange?: () => void;
  onPointerDown: (event: PointerEvent<HTMLElement>) => void;
}) {
  const mode = useQuotaDisplayMode();
  const tone = officialQuotaRowTone(row);
  const rowClass = [
    "official-quota-row",
    `tone-${tone}`,
    row.error ? "has-error" : "",
    open ? "is-open" : "is-collapsed",
    dragging ? "is-dragging" : "",
    dropTarget ? "is-drop-target" : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <li className={rowClass} data-quota-provider={row.provider}>
      <div
        className="official-quota-toolbar"
        onPointerDown={
          arrangeable
            ? (event) => {
                if (event.button !== 0) {
                  return;
                }
                onPointerDown(event);
              }
            : undefined
        }
      >
        {arrangeable ? (
          <span className="official-quota-grip" title={t("拖动排序")} aria-hidden="true" />
        ) : null}
        {arrangeable ? (
          // 折叠开关本来整行是一个 <button>，但这一行现在还塞了刷新小图标——
          // 两个 <button> 不能嵌套（浏览器会把外层标签提前截断，布局跟着乱）。
          // 换成 role="button" 的 div 自己接管键盘可达性，刷新按钮再单独挡住点击冒泡。
          <div
            role="button"
            tabIndex={0}
            className="official-quota-head official-quota-head-toggle"
            aria-expanded={open}
            onClick={onToggle}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                onToggle();
              }
            }}
          >
            <QuotaRowTitle row={row} busy={busy} disabled={disabled} onRefresh={onRefresh} />
            {open ? (
              <QuotaFreshnessMark row={row} staleAfterMinutes={staleAfterMinutes} nowMs={nowMs} />
            ) : (
              <em className="official-quota-summary">{trayQuotaRowSummary(row, mode)}</em>
            )}
            <Icon name="chevron" size={12} className="official-quota-caret" />
          </div>
        ) : (
          <div className="official-quota-head">
            <QuotaRowTitle row={row} busy={busy} disabled={disabled} onRefresh={onRefresh} />
            <QuotaFreshnessMark row={row} staleAfterMinutes={staleAfterMinutes} nowMs={nowMs} />
          </div>
        )}
      </div>
      {open ? (
        <QuotaRowBody
          row={row}
          compactReset={compactReset}
          busy={busy}
          disabled={disabled}
          onRefresh={onRefresh}
          onOpenSettings={onOpenSettings}
          onLayoutChange={onLayoutChange}
        />
      ) : null}
    </li>
  );
}

export function OfficialQuotaPlanMark({ plan }: { plan: string }) {
  return (
    <span className={officialQuotaPlanClass(plan)} title={plan}>
      <span className="official-quota-plan-label">{plan}</span>
    </span>
  );
}

function QuotaRowTitle({
  row,
  busy,
  disabled,
  onRefresh,
}: {
  row: OfficialQuotaRow;
  busy: boolean;
  disabled: boolean;
  onRefresh?: () => void;
}) {
  return (
    <div className="official-quota-title">
      <strong>
        <SourceLabel
          source={officialQuotaAttributionId(row)}
          fallback={officialQuotaRowTitle(row)}
        />
      </strong>
      {row.plan ? <OfficialQuotaPlanMark plan={row.plan} /> : null}
      {onRefresh ? (
        <Button
          variant="icon"
          className={busy ? "official-quota-refresh is-busy" : "official-quota-refresh"}
          disabled={disabled}
          onClick={(event) => {
            // 折叠开关那个 role="button" 的 div 就包在外面，点刷新不拦截会连带把它也触发。
            event.stopPropagation();
            onRefresh();
          }}
          title={busy ? t("{v0} 刷新中", { v0: row.application }) : t("刷新 {v0} 额度", { v0: row.application })}
          aria-label={busy ? t("{v0} 刷新中", { v0: row.application }) : t("刷新 {v0} 额度", { v0: row.application })}
        >
          <Icon name="refresh" size={13} />
        </Button>
      ) : null}
    </div>
  );
}

function QuotaRowBody({
  row,
  compactReset,
  busy,
  disabled,
  onRefresh,
  onOpenSettings,
  onLayoutChange,
}: {
  row: OfficialQuotaRow;
  compactReset: boolean;
  busy: boolean;
  disabled: boolean;
  onRefresh?: () => void;
  onOpenSettings?: () => void;
  onLayoutChange?: () => void;
}) {
  const notice = officialQuotaNotice(row);
  if (row.windows.length === 0) {
    return (
      <QuotaNotice
        notice={notice}
        fallback={t("尚未捕获官方额度")}
        application={row.application}
        busy={busy}
        disabled={disabled}
        onRefresh={onRefresh}
        onOpenSettings={onOpenSettings}
        onLayoutChange={onLayoutChange}
      />
    );
  }
  return (
    <>
      <OfficialQuotaWindows
        provider={officialQuotaAttributionId(row)}
        windows={row.windows}
        compactReset={compactReset}
      />
      {notice ? (
        <QuotaNotice
          notice={notice}
          application={row.application}
          busy={busy}
          disabled={disabled}
          onRefresh={onRefresh}
          onOpenSettings={onOpenSettings}
          onLayoutChange={onLayoutChange}
        />
      ) : null}
    </>
  );
}

function QuotaNotice({
  notice,
  fallback,
  application,
  busy,
  disabled,
  onRefresh,
  onOpenSettings,
  onLayoutChange,
}: {
  notice: ReturnType<typeof officialQuotaNotice>;
  fallback?: string;
  application: string;
  busy: boolean;
  disabled: boolean;
  onRefresh?: () => void;
  onOpenSettings?: () => void;
  onLayoutChange?: () => void;
}) {
  if (!notice) {
    return fallback ? <span className="muted">{fallback}</span> : null;
  }
  if (notice.kind === "todo") {
    return (
      <span className="official-quota-todo">
        {notice.text}
        {onOpenSettings ? (
          <Button variant="ghost" size="sm" onClick={onOpenSettings}>
            {t("去设置")}</Button>
        ) : null}
      </span>
    );
  }
  return (
    <div className="official-quota-error-box">
      <div className="official-quota-error-head">
        <span className="official-quota-error-summary">{notice.summary}</span>
        {notice.canRetryInline && onRefresh ? (
          <Button
            variant="ghost"
            size="sm"
            className={busy ? "official-quota-retry-btn is-busy" : "official-quota-retry-btn"}
            disabled={disabled}
            aria-busy={busy || undefined}
            title={busy ? t("{v0} 刷新中", { v0: application }) : t("重试刷新 {v0} 额度", { v0: application })}
            onClick={onRefresh}
          >
            <Icon name="refresh" size={12} />
            <span>{t("重试")}</span>
          </Button>
        ) : null}
      </div>
      <details
        className="official-quota-error-details"
        onToggle={onLayoutChange ? () => onLayoutChange() : undefined}
      >
        <summary>{t("查看原因")}</summary>
        <p className="official-quota-error-detail">{notice.detail}</p>
      </details>
    </div>
  );
}
