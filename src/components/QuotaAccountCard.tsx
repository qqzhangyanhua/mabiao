import { Icon } from "../icons";
import {
  officialQuotaAgeLabel,
  officialQuotaAmountLabel,
  officialQuotaExhaustLabel,
  officialQuotaFreshnessTitle,
  officialQuotaResetLabel,
  officialQuotaStatusLabel,
} from "../lib/officialQuotaDisplay";
import { OFFICIAL_QUOTA_PROVIDER_IDS, officialQuotaProviderLabel } from "../lib/overviewLayout";
import { quotaBarTone, type QuotaCardItem } from "../lib/quotaAccountCards";
import {
  isolatedLaunchCommand,
  supportsInPlaceSwitch,
  supportsIsolatedIdeLaunch,
  supportsOauthAdd,
  switchActionLabel,
} from "../lib/quotaAccountMeta";
import { OfficialQuotaPlanMark } from "./OfficialQuotaPanel";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";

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
  const row = card.row;
  const windows = row?.windows ?? [];
  const age = row ? officialQuotaAgeLabel(row.captured_at, nowMs) : null;
  const statusLabel = row ? officialQuotaStatusLabel(row) : card.enabled ? "等待拉取" : "已停用";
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
          {card.isCurrent ? <span className="quota-card-pill is-current">当前</span> : null}
          {recommended ? <span className="quota-card-pill is-recommended">推荐切换</span> : null}
          {card.plan ? <OfficialQuotaPlanMark plan={card.plan} /> : null}
          {!card.enabled ? <span className="quota-card-pill is-off">已停用</span> : null}
          {card.enabled && row?.todo ? <span className="quota-card-pill is-todo">待授权</span> : null}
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
            {card.account.source === "profile_dir" ? "编辑目录" : "改备注"}
          </button>
        ) : null}
      </div>

      {editing && draft && card.account ? (
        <div className="quota-card-edit">
          <input
            value={draft.name}
            aria-label={`名称「${card.account.name}」`}
            placeholder="账号名称 / 备注"
            onChange={(event) => onDraftChange({ ...draft, name: event.target.value })}
          />
          {card.account.source === "profile_dir" ? (
            <>
              <select
                aria-label={`提供方「${card.account.name}」`}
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
                  aria-label={`配置目录「${card.account.name}」`}
                  onChange={(event) => onDraftChange({ ...draft, dir: event.target.value })}
                />
                <Button size="sm" disabled={busy} onClick={onBrowseDraftDir}>
                  选择目录…
                </Button>
              </div>
            </>
          ) : null}
          <div className="row-actions">
            <Button size="sm" variant="accent" disabled={busy} onClick={onSaveEdit}>
              保存
            </Button>
            <Button size="sm" disabled={busy} onClick={onCancelEdit}>
              取消
            </Button>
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
                  title={`使用独立目录启动 ${card.providerLabel} 实例（不改动默认配置）`}
                >
                  启动实例
                </Button>
              ) : null}
              {launchCmd && onCopyLaunchCommand ? (
                <Button
                  size="sm"
                  disabled={busy}
                  onClick={onCopyLaunchCommand}
                  title={`复制启动命令：${launchCmd}`}
                >
                  {copiedLaunch ? "已复制" : "复制命令"}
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
          <span>{noticeText}</span>
          {canRecoverNotice ? (
            <Button size="sm" onClick={onReauthorize}>
              {supportsOauthAdd(card.provider) ? "重新授权" : "导入凭证"}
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
          {windows.map((window) => {
            const percent = window.used_percent;
            const amount = officialQuotaAmountLabel(window);
            const reset = officialQuotaResetLabel(card.provider, window.resets_at, true);
            const exhaust = officialQuotaExhaustLabel(window.exhaust, nowMs, true);
            const tone = percent != null ? quotaBarTone(percent) : "ok";
            return (
              <div className="quota-card-window" key={window.kind}>
                <div className="quota-card-window-top">
                  <span className="quota-card-window-label" title={window.label}>
                    {window.label}
                  </span>
                  <strong
                    className={`quota-card-window-pct tone-${tone}`}
                    title={percent != null ? `已用 ${percent.toFixed(0)}%` : undefined}
                  >
                    {percent == null ? (amount ?? "—") : `已用 ${percent.toFixed(0)}%`}
                  </strong>
                </div>
                {percent != null ? (
                  <div className="quota-card-bar" aria-hidden="true">
                    <i
                      className={`tone-${tone}`}
                      style={{ width: `${Math.min(100, Math.max(0, percent))}%` }}
                    />
                  </div>
                ) : null}
                <div className="quota-card-window-foot">
                  <span title={reset.title}>{reset.text}</span>
                  {exhaust ? <span>{exhaust}</span> : amount && percent != null ? <span>{amount}</span> : null}
                </div>
              </div>
            );
          })}
        </div>
      ) : (
        <div className="quota-card-empty">
          {!card.enabled ? "已停用，暂不拉取额度" : "暂无配额数据"}
        </div>
      )}

      {pendingDelete && card.account ? (
        <div className="quota-card-delete-confirm">
          <span>移除后该账号会从首页和托盘消失，并清除已保存凭证。</span>
          <div className="row-actions">
            <Button size="sm" variant="danger" disabled={busy} onClick={onConfirmDelete}>
              确认删除
            </Button>
            <Button size="sm" disabled={busy} onClick={onCancelDelete}>
              取消
            </Button>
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
              title={
                card.provider === "cursor"
                  ? "切换 cursor-agent CLI 登录态（不改动 Cursor 桌面端 state.vscdb）"
                  : card.provider === "antigravity"
                    ? "切换 AGY / Antigravity macOS 钥匙串登录态（不改动桌面端 state.vscdb）"
                    : `切换 ${card.providerLabel} 当前本机登录态（自动备份原凭证）`
              }
            >
              {switching ? "切换中…" : switchActionLabel(card.provider)}
            </Button>
          ) : null}
          {card.account ? (
            <button
              type="button"
              className={["custom-quota-switch", card.enabled ? "is-on" : "is-off"].join(" ")}
              role="switch"
              aria-checked={card.enabled}
              aria-label={`启用「${card.account.name}」`}
              disabled={busy}
              onClick={onToggleEnabled}
            >
              {card.enabled ? "已启用" : "已停用"}
            </button>
          ) : (
            <Button
              size="sm"
              disabled={busy}
              onClick={onSaveBuiltinLocal}
              title="将当前本机登录保存为独立额度账号，切换客户端账号后也能继续查看"
            >
              保存快照
            </Button>
          )}
          {card.refreshTarget ? (
            <Button
              variant="icon"
              className={refreshing ? "official-quota-refresh is-busy" : "official-quota-refresh"}
              disabled={busy || refreshing}
              onClick={onRefreshCard}
              title={`刷新 ${card.title} 额度`}
              aria-label={`刷新 ${card.title} 额度`}
            >
              <Icon name="refresh" size={13} />
            </Button>
          ) : null}
          {card.account ? (
            <Button
              variant="icon"
              disabled={busy}
              onClick={onRequestDelete}
              title={`删除「${card.account.name}」`}
              aria-label={`删除「${card.account.name}」`}
            >
              <Icon name="trash" size={13} />
            </Button>
          ) : null}
        </div>
      </footer>
    </article>
  );
}
