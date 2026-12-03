import { invoke } from "@tauri-apps/api/core";
import { memo, useState, type PointerEvent } from "react";
import { useTickingNow } from "../hooks/useTickingNow";
import { useTrayQuotaArrange } from "../hooks/useTrayQuotaArrange";
import { Icon } from "../icons";
import {
  OFFICIAL_QUOTA_EXHAUST_TITLE,
  officialQuotaAgeLabel,
  officialQuotaAmountLabel,
  officialQuotaEmptyCopy,
  officialQuotaExhaustLabel,
  officialQuotaFreshnessTitle,
  officialQuotaNotice,
  officialQuotaPlanClass,
  officialQuotaRefreshHint,
  officialQuotaResetLabel,
  officialQuotaRowTitle,
  officialQuotaRowTone,
  officialQuotaStatusLabel,
  officialQuotaUndetectedNote,
} from "../lib/officialQuotaDisplay";
import { applyProviderRefresh, type OfficialQuotaSink } from "../lib/officialQuotaRefresh";
import { officialQuotaAttributionId } from "../lib/overviewLayout";
import { trayQuotaRowSummary } from "../lib/trayQuotaLayout";
import type { OfficialQuotaDto, OfficialQuotaRow, OfficialQuotaWindow } from "../types";
import { EmptyState } from "./EmptyState";
import { SourceLabel } from "./SourceIcon";
import type { OfficialQuotaListProps } from "./type";
import { Button } from "./ui/Button";

const DEFAULT_STALE_AFTER_MINUTES = 10;

export const OfficialQuotaPanel = memo(function OfficialQuotaPanel({
  data,
  onQuota,
  onError,
  onOpenSettings,
}: {
  data: OfficialQuotaDto | null;
  onQuota: OfficialQuotaSink;
  onError: (error: unknown) => void;
  onOpenSettings?: (provider: string) => void;
}) {
  const rows = data?.rows ?? [];
  const undetectedNote = officialQuotaUndetectedNote(data?.undetected ?? []);
  const staleAfterMinutes = data?.stale_after_minutes ?? DEFAULT_STALE_AFTER_MINUTES;
  const [busyProviders, setBusyProviders] = useState<ReadonlySet<string>>(() => new Set());
  const [refreshingAll, setRefreshingAll] = useState(false);

  async function refreshProvider(provider: string) {
    setBusyProviders((prev) => {
      const next = new Set(prev);
      next.add(provider);
      return next;
    });
    try {
      const next = await invoke<OfficialQuotaDto>("refresh_official_quota_provider_force", {
        provider,
      });
      onQuota((current) => applyProviderRefresh(current, next, provider));
    } catch (error) {
      onError(error);
    } finally {
      setBusyProviders((prev) => {
        const next = new Set(prev);
        next.delete(provider);
        return next;
      });
    }
  }

  async function refreshAll() {
    setRefreshingAll(true);
    try {
      onQuota(await invoke<OfficialQuotaDto>("refresh_official_quota"));
    } catch (error) {
      onError(error);
    } finally {
      setRefreshingAll(false);
    }
  }

  return (
    <article className="panel official-quota-panel">
      <div className="panel-head">
        <div className="official-quota-heading">
          <h2>官方额度</h2>
          <span className="muted">账号级订阅限额，与本机估算窗口不是同一口径</span>
          {data ? (
            <span className="muted official-quota-refresh-hint">
              {officialQuotaRefreshHint(staleAfterMinutes)}
            </span>
          ) : null}
        </div>
        {rows.length > 0 ? (
          <div className="row-actions">
            <Button
              size="sm"
              disabled={refreshingAll}
              onClick={() => void refreshAll()}
              title="刷新全部官方与自定义额度"
            >
              <Icon name="refresh" size={12} />
              <span>{refreshingAll ? "刷新中…" : "刷新全部"}</span>
            </Button>
          </div>
        ) : null}
      </div>
      {rows.length === 0 ? (
        <EmptyState compact icon="clock" {...officialQuotaEmptyCopy(data)} />
      ) : (
        <>
          <OfficialQuotaList
            rows={rows}
            staleAfterMinutes={staleAfterMinutes}
            busyProviders={busyProviders}
            refreshingAll={refreshingAll}
            onRefresh={(provider) => void refreshProvider(provider)}
            onOpenSettings={onOpenSettings}
          />
          {undetectedNote ? <p className="panel-note">{undetectedNote}</p> : null}
        </>
      )}
    </article>
  );
});

export function OfficialQuotaList({
  rows,
  staleAfterMinutes = DEFAULT_STALE_AFTER_MINUTES,
  compactReset = false,
  arrangeable = false,
  busyProvider,
  busyProviders,
  refreshingAll = false,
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
      {arrange.visible.map((row) => {
        const rowBusy =
          refreshingAll ||
          (busyProviders ? busyProviders.has(row.provider) : busyProvider === row.provider);
        const rowDisabled =
          refreshingAll ||
          (busyProviders ? busyProviders.has(row.provider) : busyProvider != null);
        return (
          <QuotaRow
            key={row.provider}
            row={row}
            staleAfterMinutes={staleAfterMinutes}
            compactReset={compactReset}
            nowMs={nowMs}
            busy={rowBusy}
            disabled={rowDisabled}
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
        );
      })}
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
          <span className="official-quota-grip" title="拖动排序" aria-hidden="true" />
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
              <em className="official-quota-summary">{trayQuotaRowSummary(row)}</em>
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
          title={busy ? `${row.application} 刷新中` : `刷新 ${row.application} 额度`}
          aria-label={busy ? `${row.application} 刷新中` : `刷新 ${row.application} 额度`}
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
        fallback="尚未捕获官方额度"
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
      <div className="official-quota-todo-row">
        <span className="official-quota-todo">{notice.text}</span>
        {onOpenSettings ? (
          <Button size="sm" onClick={onOpenSettings}>
            去设置
          </Button>
        ) : null}
      </div>
    );
  }
  const canOpenSettings =
    Boolean(onOpenSettings) && /登录|凭证|密钥|过期|失效|授权/.test(notice.detail);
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
            title={busy ? `${application} 刷新中` : `重试刷新 ${application} 额度`}
            onClick={onRefresh}
          >
            <Icon name="refresh" size={12} />
            <span>重试</span>
          </Button>
        ) : null}
        {canOpenSettings && onOpenSettings ? (
          <Button variant="ghost" size="sm" onClick={onOpenSettings}>
            去设置
          </Button>
        ) : null}
      </div>
      <details
        className="official-quota-error-details"
        onToggle={onLayoutChange ? () => onLayoutChange() : undefined}
      >
        <summary>查看原因</summary>
        <p className="official-quota-error-detail">{notice.detail}</p>
      </details>
    </div>
  );
}

/**
 * 一组额度窗口的画法：有百分比就画进度条、只有金额就报金额。
 *
 * 首页、托盘与设置页「测试连接」的预览共用这一份。测试要让用户确认的是
 * 「读到的数对不对」，那它就必须和之后每天看到的那一行长得一模一样——
 * 另画一套的话，两边哪天分岔，测试确认的就不再是首页会显示的东西。
 */
export function OfficialQuotaWindows({
  provider = "",
  windows,
  compactReset = false,
}: {
  provider?: string;
  windows: OfficialQuotaWindow[];
  compactReset?: boolean;
}) {
  const nowMs = useTickingNow();
  return (
    <div className="official-quota-windows">
      {windows.map((window) => {
        const percent = window.used_percent;
        // 金额与百分比可以并存：有上限时进度条旁边补一行钱，
        // 只有余额时那一行就是这个窗口的全部内容。
        const amount = officialQuotaAmountLabel(window);
        const exhaust = officialQuotaExhaustLabel(window.exhaust, nowMs, compactReset);
        const reset = officialQuotaResetLabel(provider, window.resets_at, compactReset);
        return (
          <div
            className={exhaust ? "official-quota-window has-exhaust" : "official-quota-window"}
            key={window.kind}
          >
            <span title={window.label}>{window.label}</span>
            <strong>{percent == null ? (amount ?? "—") : `${percent.toFixed(0)}%`}</strong>
            {/* 没有百分比就不画条：一根空条读起来是「用了 0%」，而事实是「不知道上限」。 */}
            {percent == null ? null : (
              <div className="billing-bar" aria-hidden="true">
                <i style={{ width: `${Math.min(100, Math.max(0, percent))}%` }} />
              </div>
            )}
            <span className="muted" title={reset.title}>
              {reset.text}
            </span>
            {percent != null && amount ? (
              <span className="muted official-quota-amount">{amount}</span>
            ) : null}
            {exhaust ? (
              <span className="muted official-quota-exhaust" title={OFFICIAL_QUOTA_EXHAUST_TITLE}>
                {exhaust}
              </span>
            ) : null}
          </div>
        );
      })}
    </div>
  );
}
