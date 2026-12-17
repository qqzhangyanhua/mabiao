import { Icon } from "../icons";
import {
  formatAvailableCredits,
  formatLastSwitchedAt,
  OFFICIAL_QUOTA_LOCAL_ESTIMATE_NOTE,
  officialQuotaAgeLabel,
  officialQuotaAmountLabel,
  officialQuotaExhaustLabel,
  officialQuotaFreshnessTitle,
  officialQuotaLocalEstimateLabel,
  officialQuotaResetLabel,
  officialQuotaStatusLabel,
} from "../lib/officialQuotaDisplay";
import { OFFICIAL_QUOTA_PROVIDER_IDS, officialQuotaProviderLabel } from "../lib/overviewLayout";
import { quotaBarTone, type QuotaCardItem } from "../lib/quotaAccountCards";
import { quotaPace, quotaPaceTitle, shownQuotaPercent } from "../lib/quotaPace";
import {
  isolatedLaunchCommand,
  supportsInPlaceSwitch,
  supportsIsolatedIdeLaunch,
  supportsOauthAdd,
  switchActionLabel,
  switchActionTooltip,
} from "../lib/quotaAccountMeta";
import { OfficialQuotaPlanMark } from "./OfficialQuotaPanel";
import { SourceIcon } from "./SourceIcon";
import { useQuotaDisplayMode } from "./QuotaDisplayMode";
import type { QuotaRefreshFeedback } from "./type";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";
import { appCopy } from "../lib/appCopy";

export type QuotaCardEditDraft = {
  id: string;
  name: string;
  provider: string;
  dir: string;
};

export function QuotaAccountCard({
  card,
  staleAfterMinutes,
  nowMs,
  busy,
  refreshing,
  refreshFeedback,
  switching = false,
  recommended = false,
  copiedLaunch = false,
  editing,
  pendingDelete,
  draft,
  onDraftChange,
  onStartEdit,
  onCancelEdit,
  onSaveEdit,
  onBrowseDraftDir,
  onToggleEnabled,
  onRefreshCard,
  onSwitchAccount,
  onLaunchInstance,
  onCopyLaunchCommand,
  onRequestDelete,
  onCancelDelete,
  onConfirmDelete,
  onSaveBuiltinLocal,
  onReauthorize,
}: {
  card: QuotaCardItem;
  staleAfterMinutes: number;
  nowMs: number;
  busy: boolean;
  refreshing: boolean;
  refreshFeedback?: QuotaRefreshFeedback;
  switching?: boolean;
  recommended?: boolean;
  copiedLaunch?: boolean;
  editing: boolean;
  pendingDelete: boolean;
  draft: QuotaCardEditDraft | null;
  onDraftChange: (next: QuotaCardEditDraft) => void;
  onStartEdit: () => void;
  onCancelEdit: () => void;
  onSaveEdit: () => void;
  onBrowseDraftDir: () => void;
  onToggleEnabled: () => void;
  onRefreshCard: () => void;
  onSwitchAccount?: () => void;
  onLaunchInstance?: () => void;
  onCopyLaunchCommand?: () => void;
  onRequestDelete: () => void;
  onCancelDelete: () => void;
  onConfirmDelete: () => void;
  onSaveBuiltinLocal: () => void;
  onReauthorize: () => void;
}) {
  const mode = useQuotaDisplayMode();
  const row = card.row;
  const windows = row?.windows ?? [];
  const windowEstimates = windows.map((window) => officialQuotaLocalEstimateLabel(window.local_estimate));
  const hasLocalEstimate = windowEstimates.some((item) => item != null);
  const age = row ? officialQuotaAgeLabel(row.captured_at, nowMs) : null;
  const switchedAt = formatLastSwitchedAt(card.account?.last_switched_at ?? row?.last_switched_at);
  const creditsLabel = formatAvailableCredits(row?.available_credits);
  const refreshClass = refreshing
    ? "official-quota-refresh is-busy"
    : refreshFeedback === "ok"
      ? "official-quota-refresh is-ok"
      : refreshFeedback === "error"
        ? "official-quota-refresh is-fail"
        : "official-quota-refresh";
  const refreshIcon = refreshing
    ? "refresh"
    : refreshFeedback === "ok"
      ? "check"
      : refreshFeedback === "error"
        ? "xCircle"
        : "refresh";
  const statusLabel = row ? officialQuotaStatusLabel(row) : card.enabled ? t("等待拉取") : t("已停用");
  const freshnessTitle = row
    ? officialQuotaFreshnessTitle(
        row.freshness,
        row.captured_at,
        staleAfterMinutes,
        row.error,
        windows.length > 0,
      )
    : undefined;
  const noticeText = row?.todo ?? row?.error ?? null;
  const noticeIsError = Boolean(row?.error && !row?.todo);
  const canRecoverNotice =
    supportsOauthAdd(card.provider) ||
    Boolean(row?.todo) ||
    Boolean(row?.error && /登录|凭证|过期|失效|加密/.test(row.error));
  const canInPlaceSwitch =
    Boolean(card.account) &&
    card.enabled &&
    !card.isCurrent &&
    !row?.todo &&
    supportsInPlaceSwitch(card.provider) &&
    Boolean(onSwitchAccount);
  const canLaunchIde =
    Boolean(card.account) &&
    Boolean(card.profileDir) &&
    supportsIsolatedIdeLaunch(card.provider) &&
    Boolean(onLaunchInstance);
  const launchCmd = card.profileDir
    ? isolatedLaunchCommand(card.provider, card.profileDir)
    : null;
  const cardClasses = [
    "quota-card",
    card.isCurrent ? "is-current" : "",
    recommended ? "is-recommended" : "",
    !card.enabled ? "is-off" : "",
  ]
    .filter(Boolean)
    .join(" ");

  return (
    <article className={cardClasses} data-quota-card={card.key}>
      <header className="quota-card-head">
        <div className="quota-card-identity">
          <SourceIcon source={card.provider} size={16} />
          <strong className="quota-card-title" title={card.title}>
            {card.title}
          </strong>
        </div>
        <div className="quota-card-badges">
          {card.isCurrent ? <span className="quota-card-pill is-current">{t("当前")}</span> : null}
          {recommended ? <span className="quota-card-pill is-recommended">{t("推荐切换")}</span> : null}
          {card.plan ? <OfficialQuotaPlanMark plan={card.plan} /> : null}
          {!card.enabled ? <span className="quota-card-pill is-off">{t("已停用")}</span> : null}
          {card.enabled && row?.todo ? <span className="quota-card-pill is-todo">{t("待授权")}</span> : null}
        </div>
      </header>

      <div className="quota-card-meta">
        <span className="quota-card-chip">{card.providerLabel}</span>
        <span className="quota-card-chip">{card.sourceLabel}</span>
        {card.subtitle ? (
          <span className="quota-card-hint" title={card.subtitle}>
            {card.subtitle}
          </span>
        ) : null}
        {card.account && !editing ? (
          <button
            type="button"
            className="quota-card-alias-btn"
            disabled={busy}
            onClick={onStartEdit}
          >
            {card.account.source === "profile_dir" ? t("编辑目录") : t("改备注")}
          </button>
        ) : null}
      </div>

      {switchedAt ? (
        <div className="quota-card-switched-at" title={switchedAt.title}>
          <Icon name="clock" size={11} />
          <span>{switchedAt.text}</span>
        </div>
      ) : null}

      {editing && draft && card.account ? (
        <div className="quota-card-edit">
          <input
            value={draft.name}
            aria-label={t("名称「{v0}」", { v0: card.account.name })}
            placeholder={t("账号名称 / 备注")}
            onChange={(event) => onDraftChange({ ...draft, name: event.target.value })}
          />
          {card.account.source === "profile_dir" ? (
            <>
              <select
                aria-label={t("提供方「{v0}」", { v0: card.account.name })}
                value={draft.provider}
                onChange={(event) => onDraftChange({ ...draft, provider: event.target.value })}
              >
                {OFFICIAL_QUOTA_PROVIDER_IDS.map((id) => (
                  <option key={id} value={id}>
                    {officialQuotaProviderLabel(id)}
                  </option>
                ))}
              </select>
              <div className="quota-dir-picker-row">
                <input
                  value={draft.dir}
                  aria-label={t("配置目录「{v0}」", { v0: card.account.name })}
                  onChange={(event) => onDraftChange({ ...draft, dir: event.target.value })}
                />
                <Button size="sm" disabled={busy} onClick={onBrowseDraftDir}>
                  {t("选择目录…")}</Button>
              </div>
            </>
          ) : null}
          <div className="row-actions">
            <Button size="sm" variant="accent" disabled={busy} onClick={onSaveEdit}>
              {t("保存")}</Button>
            <Button size="sm" disabled={busy} onClick={onCancelEdit}>
              {t("取消")}</Button>
          </div>
        </div>
      ) : null}

      {card.profileDir && !editing ? (
        <div className="quota-card-profile-row">
          <code className="quota-account-dir" title={card.profileDir}>
            {card.profileDir}
          </code>
          {canLaunchIde || (launchCmd && onCopyLaunchCommand) ? (
            <div className="quota-card-profile-actions">
              {canLaunchIde ? (
                <Button
                  size="sm"
                  variant={recommended ? "accent" : undefined}
                  disabled={busy}
                  onClick={onLaunchInstance}
                  title={t("使用独立目录启动 {v0} 实例（不改动默认配置）", { v0: card.providerLabel })}
                >
                  {t("启动实例")}</Button>
              ) : null}
              {launchCmd && onCopyLaunchCommand ? (
                <Button
                  size="sm"
                  disabled={busy}
                  onClick={onCopyLaunchCommand}
                  title={t("复制启动命令：{v0}", { v0: launchCmd })}
                >
                  {copiedLaunch ? t("已复制") : t("复制命令")}
                </Button>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}

      {noticeText && card.enabled ? (
        <div
          className={noticeIsError ? "quota-card-notice is-error" : "quota-card-notice"}
          role={noticeIsError ? "alert" : undefined}
        >
          <span>{noticeText ? appCopy(noticeText) : null}</span>
          {canRecoverNotice ? (
            <Button size="sm" onClick={onReauthorize}>
              {supportsOauthAdd(card.provider) ? t("重新授权") : t("导入凭证")}
            </Button>
          ) : null}
        </div>
      ) : null}

      {windows.length > 0 ? (
        <div
          className={
            windows.length === 1 ? "quota-card-windows is-single" : "quota-card-windows"
          }
        >
          {windows.map((window, index) => {
            const percent = window.used_percent;
            const amount = officialQuotaAmountLabel(window);
            const reset = officialQuotaResetLabel(card.provider, window.resets_at, true);
            const exhaust = officialQuotaExhaustLabel(window.exhaust, nowMs, true);
            const estimate = windowEstimates[index] ?? null;
            const tone = percent != null ? quotaBarTone(percent) : "ok";
            const pace =
              percent == null
                ? null
                : quotaPace({
                    usedPercent: percent,
                    windowSeconds: window.window_seconds,
                    resetsAt: window.resets_at,
                    mode,
                    nowMs,
                  });
            const shown =
              percent == null ? null : (pace?.shownPercent ?? shownQuotaPercent(percent, mode));
            const number =
              shown == null
                ? (amount ?? "—")
                : mode === "remaining"
                  ? t("剩 {v0}%", { v0: shown.toFixed(0) })
                  : t("已用 {v0}%", { v0: shown.toFixed(0) });
            const hover = pace ? quotaPaceTitle(pace) : shown != null ? number : undefined;
            return (
              <div className="quota-card-window" key={window.kind}>
                <div className="quota-card-window-top">
                  <span className="quota-card-window-label" title={appCopy(window.label)}>
                    {appCopy(window.label)}
                  </span>
                  <strong className={`quota-card-window-pct tone-${tone}`} title={hover}>
                    {number}
                  </strong>
                </div>
                {shown != null ? (
                  <div
                    className={pace ? "quota-card-bar has-pace" : "quota-card-bar"}
                    title={hover}
                    aria-hidden="true"
                  >
                    <i
                      className={`tone-${tone}`}
                      style={{ width: `${Math.min(100, Math.max(0, shown))}%` }}
                    />
                    {pace ? (
                      <span className="quota-pace-tick" style={{ left: `${pace.tickPercent}%` }} />
                    ) : null}
                  </div>
                ) : null}
                <div className="quota-card-window-foot">
                  <span title={reset.title}>{reset.text}</span>
                  {exhaust ? <span>{exhaust}</span> : amount && percent != null ? <span>{amount}</span> : null}
                </div>
                {estimate ? (
                  <div
                    className={
                      estimate.period === "previous"
                        ? "quota-card-estimate is-previous"
                        : "quota-card-estimate"
                    }
                    data-quota-local-estimate={estimate.period}
                    title={estimate.title}
                  >
                    {estimate.text}
                  </div>
                ) : null}
              </div>
            );
          })}
        </div>
      ) : (
        <div className="quota-card-empty">
          {!card.enabled ? t("已停用，暂不拉取额度") : t("暂无配额数据")}
        </div>
      )}
      {creditsLabel ? (
        <div className="quota-card-credits">
          <Icon name="sparkles" size={12} />
          <span>{creditsLabel}</span>
        </div>
      ) : null}
      {hasLocalEstimate ? (
        <p className="quota-card-estimate-note">{t(OFFICIAL_QUOTA_LOCAL_ESTIMATE_NOTE)}</p>
      ) : null}

      {pendingDelete && card.account ? (
        <div className="quota-card-delete-confirm">
          <span>{t("移除后该账号会从首页和托盘消失，并清除已保存凭证。")}</span>
          <div className="row-actions">
            <Button size="sm" variant="danger" disabled={busy} onClick={onConfirmDelete}>
              {t("确认删除")}</Button>
            <Button size="sm" disabled={busy} onClick={onCancelDelete}>
              {t("取消")}</Button>
          </div>
        </div>
      ) : null}

      <footer className="quota-card-foot">
        <span
          className={row?.error ? "quota-card-time is-error" : "quota-card-time"}
          title={freshnessTitle}
        >
          <Icon name="clock" size={12} />
          <span>{age ? `${statusLabel} · ${age}` : statusLabel}</span>
        </span>
        <div className="quota-card-actions">
          {canInPlaceSwitch ? (
            <Button
              size="sm"
              variant={recommended ? "accent" : undefined}
              disabled={busy || switching}
              onClick={onSwitchAccount}
              title={switchActionTooltip(card.provider, card.providerLabel)}
            >
              {switching ? t("切换中…") : switchActionLabel(card.provider)}
            </Button>
          ) : null}
          {card.account ? (
            <button
              type="button"
              className={["custom-quota-switch", card.enabled ? "is-on" : "is-off"].join(" ")}
              role="switch"
              aria-checked={card.enabled}
              aria-label={t("启用「{v0}」", { v0: card.account.name })}
              disabled={busy}
              onClick={onToggleEnabled}
            >
              {card.enabled ? t("已启用") : t("已停用")}
            </button>
          ) : (
            <Button
              size="sm"
              disabled={busy}
              onClick={onSaveBuiltinLocal}
              title={t("将当前本机登录保存为独立额度账号，切换客户端账号后也能继续查看")}
            >
              {t("保存快照")}</Button>
          )}
          {card.refreshTarget ? (
            <Button
              variant="icon"
              className={refreshClass}
              disabled={busy || refreshing}
              onClick={onRefreshCard}
              title={t("刷新 {v0} 额度", { v0: card.title })}
              aria-label={t("刷新 {v0} 额度", { v0: card.title })}
            >
              <Icon name={refreshIcon} size={13} />
            </Button>
          ) : null}
          {card.account ? (
            <Button
              variant="icon"
              disabled={busy}
              onClick={onRequestDelete}
              title={t("删除「{v0}」", { v0: card.account.name })}
              aria-label={t("删除「{v0}」", { v0: card.account.name })}
            >
              <Icon name="trash" size={13} />
            </Button>
          ) : null}
        </div>
      </footer>
    </article>
  );
}
