import { type PointerEvent } from "react";
import { useTickingNow } from "../hooks/useTickingNow";
import { useTrayQuotaArrange } from "../hooks/useTrayQuotaArrange";
import { Icon } from "../icons";
import {
  formatAvailableCredits,
  formatLastSwitchedAt,
  isOfficialQuotaCooldownError,
  needsOfficialQuotaRecovery,
  officialQuotaAgeLabel,
  officialQuotaFreshnessTitle,
  officialQuotaNotice,
  officialQuotaPlanClass,
  officialQuotaRowTitle,
  officialQuotaRowTone,
  officialQuotaStatusLabel,
} from "../lib/officialQuotaDisplay";
import {
  acctProviderSlug,
  officialQuotaAttributionId,
  officialQuotaProviderLabel,
  type OfficialQuotaProviderId,
} from "../lib/overviewLayout";
import {
  builtinQuotaProviderOf,
  supportsInPlaceSwitch,
  supportsIsolatedIdeLaunch,
  supportsOauthAdd,
  switchActionTooltip,
} from "../lib/quotaAccountMeta";
import { groupOfficialQuotaRows } from "../lib/quotaSummary";
import { trayQuotaRowSummary } from "../lib/trayQuotaLayout";
import type { OfficialQuotaRow } from "../types";
import { OfficialQuotaWindows } from "./OfficialQuotaWindows";
import { QuotaSummaryBar } from "./QuotaSummaryBar";
import { useQuotaDisplayMode } from "./QuotaDisplayMode";
import { SourceLabel } from "./SourceIcon";
import type { OfficialQuotaListProps, QuotaRefreshFeedback } from "./type";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function OfficialQuotaList({
  rows,
  staleAfterMinutes = 10,
  compactReset = false,
  arrangeable = false,
  summarize = false,
  showLocalEstimate = true,
  busyProvider,
  busyProviders,
  switchingAccountId = null,
  launchingAccountId = null,
  recommendedAccountIds,
  refreshFeedback,
  onRefresh,
  onForceRefresh,
  onRecoverAccount,
  onSwitchAccount,
  onLaunchInstance,
  onOpenSettings,
  onArrange,
}: OfficialQuotaListProps) {
  const nowMs = useTickingNow();
  const arrange = useTrayQuotaArrange(rows, arrangeable, onArrange);
  const showSummary = summarize && !arrangeable;
  const blocks = showSummary ? groupOfficialQuotaRows(arrange.visible) : null;
  const providerCounts = new Map<OfficialQuotaProviderId, number>();
  for (const row of arrange.visible) {
    const builtin = builtinQuotaProviderOf(row);
    if (builtin) {
      providerCounts.set(builtin, (providerCounts.get(builtin) ?? 0) + 1);
    }
  }
  const actionBusy = switchingAccountId !== null || launchingAccountId !== null;

  function rowSwitchInfo(row: OfficialQuotaRow, inMultiAccountGroup: boolean) {
    const builtin = builtinQuotaProviderOf(row);
    const isManaged = acctProviderSlug(row.provider) !== null;
    const isCurrent = inMultiAccountGroup && Boolean(row.is_active_local);
    const canSwitch =
      inMultiAccountGroup &&
      Boolean(onSwitchAccount) &&
      isManaged &&
      !row.is_active_local &&
      !row.todo &&
      builtin !== null &&
      supportsInPlaceSwitch(builtin);
    const canLaunch =
      inMultiAccountGroup &&
      Boolean(onLaunchInstance) &&
      isManaged &&
      Boolean(row.has_profile_dir) &&
      builtin !== null &&
      supportsIsolatedIdeLaunch(builtin);
    return { builtin, isCurrent, canSwitch, canLaunch };
  }

  function renderRow(
    row: OfficialQuotaRow,
    options: { inMultiAccountGroup: boolean; groupHasSwitchBar: boolean } = {
      inMultiAccountGroup: false,
      groupHasSwitchBar: false,
    },
  ) {
    const { builtin, isCurrent, canSwitch, canLaunch } = rowSwitchInfo(
      row,
      options.inMultiAccountGroup,
    );
    const rowBusy = busyProviders?.has(row.provider) === true || busyProvider === row.provider;
    const isRecommended =
      !arrangeable && !isCurrent && recommendedAccountIds?.has(row.provider) === true;
    return (
      <QuotaRow
        key={row.provider}
        row={row}
        builtinProvider={builtin}
        staleAfterMinutes={staleAfterMinutes}
        compactReset={compactReset}
        showLocalEstimate={showLocalEstimate}
        nowMs={nowMs}
        busy={rowBusy}
        disabled={rowBusy}
        refreshFeedback={refreshFeedback?.[row.provider]}
        isCurrent={isCurrent}
        isRecommended={isRecommended}
        showCurrentFooter={isCurrent && options.groupHasSwitchBar}
        canSwitch={canSwitch}
        switching={switchingAccountId === row.provider}
        canLaunch={canLaunch}
        launching={launchingAccountId === row.provider}
        switchDisabled={actionBusy}
        onRefresh={onRefresh ? () => onRefresh(row.provider) : undefined}
        onForceRefresh={onForceRefresh ? () => onForceRefresh(row.provider) : undefined}
        onRecoverAccount={
          builtin && onRecoverAccount ? () => onRecoverAccount(builtin) : undefined
        }
        onSwitchAccount={canSwitch && onSwitchAccount ? () => onSwitchAccount(row.provider) : undefined}
        onLaunchInstance={
          canLaunch && onLaunchInstance ? () => onLaunchInstance(row.provider) : undefined
        }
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
  }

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
      {blocks
        ? blocks.flatMap((block) => {
            const inMultiAccountGroup =
              block.rows.length > 1 && builtinQuotaProviderOf(block.rows[0]) !== null;
            const groupHasSwitchBar =
              inMultiAccountGroup &&
              block.rows.some((row) => {
                const info = rowSwitchInfo(row, true);
                return info.canSwitch || info.canLaunch;
              });
            const items = block.rows.map((row) =>
              renderRow(row, { inMultiAccountGroup, groupHasSwitchBar }),
            );
            if (!block.summary) return items;
            return [
              <li
                key={`summary:${block.summary.provider}`}
                className="quota-summary-slot"
                data-quota-summary={block.summary.provider}
              >
                <QuotaSummaryBar summary={block.summary} surface="home" />
              </li>,
              ...items,
            ];
          })
        : arrange.visible.map((row) => {
            const builtin = builtinQuotaProviderOf(row);
            const inMultiAccountGroup =
              builtin !== null && (providerCounts.get(builtin) ?? 0) > 1;
            return renderRow(row, { inMultiAccountGroup, groupHasSwitchBar: false });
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
  builtinProvider,
  staleAfterMinutes,
  compactReset,
  showLocalEstimate,
  nowMs,
  busy,
  disabled,
  refreshFeedback,
  isCurrent,
  isRecommended,
  showCurrentFooter,
  canSwitch,
  switching,
  canLaunch,
  launching,
  switchDisabled,
  onRefresh,
  onForceRefresh,
  onRecoverAccount,
  onSwitchAccount,
  onLaunchInstance,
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
  builtinProvider: OfficialQuotaProviderId | null;
  staleAfterMinutes: number;
  compactReset: boolean;
  showLocalEstimate: boolean;
  nowMs: number;
  busy: boolean;
  disabled: boolean;
  refreshFeedback?: QuotaRefreshFeedback;
  isCurrent: boolean;
  isRecommended: boolean;
  showCurrentFooter: boolean;
  canSwitch: boolean;
  switching: boolean;
  canLaunch: boolean;
  launching: boolean;
  switchDisabled: boolean;
  onRefresh?: () => void;
  onForceRefresh?: () => void;
  onRecoverAccount?: () => void;
  onSwitchAccount?: () => void;
  onLaunchInstance?: () => void;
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
  const switchedAt = !arrangeable ? formatLastSwitchedAt(row.last_switched_at) : null;
  const showFooter = open && !arrangeable && (canSwitch || canLaunch || showCurrentFooter);
  const rowClass = [
    "official-quota-row",
    `tone-${tone}`,
    isCurrent ? "is-current" : "",
    isRecommended ? "is-recommended" : "",
    showFooter ? "has-footer" : "",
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
            <QuotaRowTitle
              row={row}
              builtinProvider={builtinProvider}
              isCurrent={isCurrent}
              isRecommended={isRecommended}
              busy={busy}
              disabled={disabled}
              refreshFeedback={refreshFeedback}
              traySwitch={arrangeable && canSwitch && Boolean(onSwitchAccount)}
              trayLaunch={arrangeable && !canSwitch && canLaunch && Boolean(onLaunchInstance)}
              switching={switching}
              launching={launching}
              switchDisabled={switchDisabled}
              onRefresh={onRefresh}
              onSwitchAccount={onSwitchAccount}
              onLaunchInstance={onLaunchInstance}
            />
            {open ? (
              <QuotaFreshnessMark row={row} staleAfterMinutes={staleAfterMinutes} nowMs={nowMs} />
            ) : (
              <em className="official-quota-summary">{trayQuotaRowSummary(row, mode)}</em>
            )}
            <Icon name="chevron" size={12} className="official-quota-caret" />
          </div>
        ) : (
          <div className="official-quota-head">
            <QuotaRowTitle
              row={row}
              builtinProvider={builtinProvider}
              isCurrent={isCurrent}
              isRecommended={isRecommended}
              busy={busy}
              disabled={disabled}
              refreshFeedback={refreshFeedback}
              traySwitch={false}
              trayLaunch={false}
              switching={false}
              launching={false}
              switchDisabled={false}
              onRefresh={onRefresh}
            />
            <QuotaFreshnessMark row={row} staleAfterMinutes={staleAfterMinutes} nowMs={nowMs} />
          </div>
        )}
      </div>
      {open && switchedAt ? (
        <div className="official-quota-switched-at" title={switchedAt.title}>
          <Icon name="clock" size={11} />
          <span>{switchedAt.text}</span>
        </div>
      ) : null}
      {open ? (
        <QuotaRowBody
          row={row}
          builtinProvider={builtinProvider}
          compactReset={compactReset}
          showLocalEstimate={showLocalEstimate}
          busy={busy}
          disabled={disabled}
          onRefresh={onRefresh}
          onForceRefresh={onForceRefresh}
          onRecoverAccount={onRecoverAccount}
          onOpenSettings={onOpenSettings}
          onLayoutChange={onLayoutChange}
        />
      ) : null}
      {showFooter ? (
        <div className="official-quota-row-foot">
          {showCurrentFooter ? (
            <span className="official-quota-current-state">
              <Icon name="checkCircle" size={12} />
              <span>{t("当前使用中")}</span>
            </span>
          ) : null}
          {canSwitch || canLaunch ? (
            <div className="official-quota-row-actions">
              {canSwitch && builtinProvider ? (
                <Button
                  variant={isRecommended ? "accent" : "ghost"}
                  size="sm"
                  className={
                    switching ? "official-quota-switch-btn is-busy" : "official-quota-switch-btn"
                  }
                  disabled={switchDisabled}
                  onClick={onSwitchAccount}
                  title={switchActionTooltip(builtinProvider)}
                >
                  <Icon name={switching ? "refresh" : "play"} size={12} />
                  <span>{switching ? t("切换中…") : t("切换账号")}</span>
                </Button>
              ) : null}
              {canLaunch && builtinProvider ? (
                <Button
                  variant={isRecommended ? "accent" : "ghost"}
                  size="sm"
                  className={
                    launching ? "official-quota-switch-btn is-busy" : "official-quota-switch-btn"
                  }
                  disabled={switchDisabled}
                  onClick={onLaunchInstance}
                  title={t("使用独立目录启动 {v0} 实例（不改动默认配置）", {
                    v0: officialQuotaProviderLabel(builtinProvider),
                  })}
                >
                  <Icon name={launching ? "refresh" : "externalLink"} size={12} />
                  <span>{t("启动实例")}</span>
                </Button>
              ) : null}
            </div>
          ) : null}
        </div>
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
  builtinProvider,
  isCurrent,
  isRecommended,
  busy,
  disabled,
  refreshFeedback,
  traySwitch,
  trayLaunch,
  switching,
  launching,
  switchDisabled,
  onRefresh,
  onSwitchAccount,
  onLaunchInstance,
}: {
  row: OfficialQuotaRow;
  builtinProvider: OfficialQuotaProviderId | null;
  isCurrent: boolean;
  isRecommended: boolean;
  busy: boolean;
  disabled: boolean;
  refreshFeedback?: QuotaRefreshFeedback;
  traySwitch: boolean;
  trayLaunch: boolean;
  switching: boolean;
  launching: boolean;
  switchDisabled: boolean;
  onRefresh?: () => void;
  onSwitchAccount?: () => void;
  onLaunchInstance?: () => void;
}) {
  const title = officialQuotaRowTitle(row);
  const refreshClass = busy
    ? "official-quota-refresh is-busy"
    : refreshFeedback === "ok"
      ? "official-quota-refresh is-ok"
      : refreshFeedback === "error"
        ? "official-quota-refresh is-fail"
        : "official-quota-refresh";
  const refreshIcon = busy
    ? "refresh"
    : refreshFeedback === "ok"
      ? "check"
      : refreshFeedback === "error"
        ? "xCircle"
        : "refresh";
  return (
    <div className="official-quota-title">
      <strong title={title}>
        <SourceLabel source={officialQuotaAttributionId(row)} fallback={title} />
      </strong>
      {isCurrent ? <span className="official-quota-current-pill">{t("当前")}</span> : null}
      {isRecommended ? (
        <span className="official-quota-recommended-pill">{t("推荐切换")}</span>
      ) : null}
      {row.plan ? <OfficialQuotaPlanMark plan={row.plan} /> : null}
      {traySwitch && builtinProvider && onSwitchAccount ? (
        <Button
          variant="ghost"
          size="sm"
          className={
            switching
              ? "official-quota-tray-switch-btn is-busy"
              : "official-quota-tray-switch-btn"
          }
          disabled={switchDisabled}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.stopPropagation();
            onSwitchAccount();
          }}
          title={switchActionTooltip(builtinProvider)}
          aria-label={t("快速切换到 {v0}", { v0: title })}
        >
          <Icon name={switching ? "refresh" : "play"} size={10} />
          <span>{switching ? t("切换中…") : t("切换")}</span>
        </Button>
      ) : null}
      {trayLaunch && builtinProvider && onLaunchInstance ? (
        <Button
          variant="ghost"
          size="sm"
          className={
            launching
              ? "official-quota-tray-switch-btn is-busy"
              : "official-quota-tray-switch-btn"
          }
          disabled={switchDisabled}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.stopPropagation();
            onLaunchInstance();
          }}
          title={t("使用独立目录启动 {v0} 实例（不改动默认配置）", {
            v0: officialQuotaProviderLabel(builtinProvider),
          })}
          aria-label={t("启动 {v0} 隔离实例", { v0: title })}
        >
          <Icon name={launching ? "refresh" : "externalLink"} size={10} />
          <span>{t("启动")}</span>
        </Button>
      ) : null}
      {onRefresh ? (
        <Button
          variant="icon"
          className={refreshClass}
          disabled={disabled}
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            // 折叠开关那个 role="button" 的 div 就包在外面，点刷新不拦截会连带把它也触发。
            event.stopPropagation();
            onRefresh();
          }}
          title={
            busy
              ? t("{v0} 刷新中", { v0: row.application })
              : t("刷新 {v0} 额度", { v0: row.application })
          }
          aria-label={
            busy
              ? t("{v0} 刷新中", { v0: row.application })
              : t("刷新 {v0} 额度", { v0: row.application })
          }
        >
          <Icon name={refreshIcon} size={13} />
        </Button>
      ) : null}
    </div>
  );
}

function QuotaRowBody({
  row,
  builtinProvider,
  compactReset,
  showLocalEstimate,
  busy,
  disabled,
  onRefresh,
  onForceRefresh,
  onRecoverAccount,
  onOpenSettings,
  onLayoutChange,
}: {
  row: OfficialQuotaRow;
  builtinProvider: OfficialQuotaProviderId | null;
  compactReset: boolean;
  showLocalEstimate: boolean;
  busy: boolean;
  disabled: boolean;
  onRefresh?: () => void;
  onForceRefresh?: () => void;
  onRecoverAccount?: () => void;
  onOpenSettings?: () => void;
  onLayoutChange?: () => void;
}) {
  const notice = officialQuotaNotice(row);
  const cooldown = isOfficialQuotaCooldownError(row.error);
  const needsRecovery = needsOfficialQuotaRecovery(row);
  const creditsLabel = formatAvailableCredits(row.available_credits);
  if (row.windows.length === 0) {
    return (
      <>
        <QuotaNotice
          notice={notice}
          cooldown={cooldown}
          needsRecovery={needsRecovery}
          builtinProvider={builtinProvider}
          fallback={t("尚未捕获官方额度")}
          application={row.application}
          busy={busy}
          disabled={disabled}
          onRefresh={onRefresh}
          onForceRefresh={onForceRefresh}
          onRecoverAccount={onRecoverAccount}
          onOpenSettings={onOpenSettings}
          onLayoutChange={onLayoutChange}
        />
        {creditsLabel ? (
          <div className="official-quota-credits">
            <Icon name="sparkles" size={12} />
            <span>{creditsLabel}</span>
          </div>
        ) : null}
      </>
    );
  }
  return (
    <>
      <OfficialQuotaWindows
        provider={officialQuotaAttributionId(row)}
        windows={row.windows}
        compactReset={compactReset}
        showLocalEstimate={showLocalEstimate}
      />
      {creditsLabel ? (
        <div className="official-quota-credits">
          <Icon name="sparkles" size={12} />
          <span>{creditsLabel}</span>
        </div>
      ) : null}
      {notice ? (
        <QuotaNotice
          notice={notice}
          cooldown={cooldown}
          needsRecovery={needsRecovery}
          builtinProvider={builtinProvider}
          application={row.application}
          busy={busy}
          disabled={disabled}
          onRefresh={onRefresh}
          onForceRefresh={onForceRefresh}
          onRecoverAccount={onRecoverAccount}
          onOpenSettings={onOpenSettings}
          onLayoutChange={onLayoutChange}
        />
      ) : null}
    </>
  );
}

function QuotaNotice({
  notice,
  cooldown,
  needsRecovery,
  builtinProvider,
  fallback,
  application,
  busy,
  disabled,
  onRefresh,
  onForceRefresh,
  onRecoverAccount,
  onOpenSettings,
  onLayoutChange,
}: {
  notice: ReturnType<typeof officialQuotaNotice>;
  cooldown: boolean;
  needsRecovery: boolean;
  builtinProvider: OfficialQuotaProviderId | null;
  fallback?: string;
  application: string;
  busy: boolean;
  disabled: boolean;
  onRefresh?: () => void;
  onForceRefresh?: () => void;
  onRecoverAccount?: () => void;
  onOpenSettings?: () => void;
  onLayoutChange?: () => void;
}) {
  if (!notice) {
    return fallback ? <span className="muted">{fallback}</span> : null;
  }
  const recoverLabel =
    builtinProvider && supportsOauthAdd(builtinProvider) ? t("重新授权") : t("导入凭证");
  if (notice.kind === "todo") {
    return (
      <span className="official-quota-todo">
        {notice.text}
        {builtinProvider && onRecoverAccount ? (
          <Button variant="ghost" size="sm" onClick={onRecoverAccount}>
            {recoverLabel}
          </Button>
        ) : null}
        {onOpenSettings ? (
          <Button variant="ghost" size="sm" onClick={onOpenSettings}>
            {t("去设置")}
          </Button>
        ) : null}
      </span>
    );
  }
  return (
    <div className="official-quota-error-box">
      <div className="official-quota-error-head">
        <span className="official-quota-error-summary">{notice.summary}</span>
        {cooldown && onForceRefresh ? (
          <Button
            variant="ghost"
            size="sm"
            className={busy ? "official-quota-retry-btn is-busy" : "official-quota-retry-btn"}
            disabled={disabled}
            aria-busy={busy || undefined}
            title={
              busy
                ? t("{v0} 刷新中", { v0: application })
                : t("跳过冷却立即刷新 {v0}", { v0: application })
            }
            onClick={onForceRefresh}
          >
            <Icon name="refresh" size={12} />
            <span>{t("强制重试")}</span>
          </Button>
        ) : notice.canRetryInline && onRefresh ? (
          <Button
            variant="ghost"
            size="sm"
            className={busy ? "official-quota-retry-btn is-busy" : "official-quota-retry-btn"}
            disabled={disabled}
            aria-busy={busy || undefined}
            title={
              busy
                ? t("{v0} 刷新中", { v0: application })
                : t("重试刷新 {v0} 额度", { v0: application })
            }
            onClick={onRefresh}
          >
            <Icon name="refresh" size={12} />
            <span>{t("重试")}</span>
          </Button>
        ) : null}
        {needsRecovery && builtinProvider && onRecoverAccount ? (
          <Button
            variant="ghost"
            size="sm"
            className="official-quota-recover-btn"
            disabled={disabled}
            onClick={onRecoverAccount}
          >
            {recoverLabel}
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
