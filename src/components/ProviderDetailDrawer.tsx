import { useMemo, type ReactNode, type RefObject } from "react";
import { Icon } from "../icons";
import {
  formatCacheHitRate,
  formatCompact,
  formatTokens,
  formatTokensPerSecond,
  formatTtft,
  formatUsd,
  formatUsdAmount,
  providerChannelLabel,
} from "../lib/format";
import { speedDashTitle } from "../lib/speedAbsent";
import { canInlinePriceModel, type InlinePriceTarget } from "../lib/inlinePrice";
import type { Filter, ProviderRow } from "../types";
import { BreakdownCallTable } from "./BreakdownCallTable";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { displayedShare, displayedTokens } from "../lib/tokenDisplayBasis";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { ModelLabel, VendorIcon } from "./VendorIcon";
import { t } from "../i18n/index";

export function ProviderDetailDrawer({
  row,
  titleId,
  bodyRef,
  headerActions,
  filter,
  revision,
  onApplyGlobalProvider,
  onOpenConversation,
  onSetPrice,
  onError,
}: {
  row: ProviderRow;
  titleId: string;
  bodyRef: RefObject<HTMLDivElement | null>;
  headerActions: ReactNode;
  filter: Filter;
  revision: string;
  onApplyGlobalProvider?: (provider: string) => void;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
  onError?: (error: unknown) => void;
}) {
  const basis = useTokenDisplayBasis();
  const tokens = displayedTokens(row, basis);
  const share = displayedShare(row, basis);
  const scopedFilter = useMemo<Filter>(
    () => ({ ...filter, providers: [row.provider] }),
    [filter, row.provider],
  );
  const alreadyScoped =
    filter.providers.length === 1 && filter.providers[0] === row.provider;

  return (
    <section className="side-drawer-content">
      <header className="side-drawer-head">
        <div className="side-drawer-head-top">
          <div className="provider-drawer-title">
            <VendorIcon name={row.provider || row.display_name} size={18} />
            <h2 id={titleId} title={row.display_name}>
              {row.display_name}
            </h2>
            <span className={`channel-badge ${row.channel}`}>
              {providerChannelLabel(row.channel)}
            </span>
          </div>
          {headerActions}
        </div>
        <div className="side-drawer-head-meta">
          <p className="panel-note">
            {t("覆盖")} {formatTokens(row.model_count)} {t("个模型 ·")} {formatTokens(row.source_count)} {t("个来源 ·")}{" "}
            {formatTokens(row.session_count)} {t("个会话")}</p>
          {onApplyGlobalProvider ? (
            <Button
              variant="ghost"
              size="sm"
              disabled={alreadyScoped}
              onClick={() => onApplyGlobalProvider(row.provider)}
              title={t("将该接口写入顶部全局筛选，便于跨页面联动查看")}
            >
              <Icon name="filter" size={12} />
              {alreadyScoped ? t("已全局筛选") : t("设为全局筛选")}
            </Button>
          ) : null}
        </div>
      </header>

      <div ref={bodyRef} className="side-drawer-body provider-drawer-body">
        <section className="provider-drawer-metrics" aria-label={t("接口指标摘要")}>
          <div className="provider-drawer-metric">
            <span>{t("总 Token")}</span>
            <strong title={formatTokens(tokens)}>{formatCompact(tokens)}</strong>
            <small>{t("占比")} {(share * 100).toFixed(1)}%</small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("费用")}</span>
            <strong>{formatUsd(row.cost, row.unpriced)}</strong>
            <small>{row.unpriced ? t("含未配置单价") : t("已全部计价")}</small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("调用 / 会话")}</span>
            <strong>{formatTokens(row.call_count)}</strong>
            <small>{formatTokens(row.session_count)} {t("个会话")}</small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("缓存命中率")}</span>
            <strong>{formatCacheHitRate(row.cache_hit_rate)}</strong>
            <small>{t("缓存读")} {formatCompact(row.cache_read_tokens)}</small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("缓存省钱估算")}</span>
            <strong>
              {row.cache_savings_usd != null ? formatUsdAmount(row.cache_savings_usd) : "—"}
            </strong>
            <small>{t("输入与缓存读差价")}</small>
          </div>
          <div className="provider-drawer-metric">
            <span>{t("出字速度中位数 / 首字")}</span>
            <strong
              title={speedDashTitle(
                formatTokensPerSecond(row.tokens_per_second),
                row.tokens_per_second,
                row.speed_absent_reason,
              )}
            >
              {formatTokensPerSecond(row.tokens_per_second)}
            </strong>
            <small>{t("首字")} {formatTtft(row.ttft_ms)}</small>
          </div>
        </section>

        {row.sources.length > 0 ? (
          <section className="provider-drawer-section">
            <div className="provider-drawer-section-head">
              <h3>{t("调用来源")}</h3>
              <span className="muted">{t("按 Token 降序")}</span>
            </div>
            <div className="provider-source-pills">
              {row.sources.map((source) => (
                <span key={source} className="provider-source-pill">
                  <SourceLabel source={source} size={14} />
                </span>
              ))}
            </div>
          </section>
        ) : null}

        {row.top_models.length > 0 ? (
          <section className="provider-drawer-section">
            <div className="provider-drawer-section-head">
              <h3>{t("模型构成")}</h3>
              <span className="muted">
                {row.model_count > row.top_models.length
                  ? t("共 {v0} 个模型，展示 Top {v1}", { v0: row.model_count, v1: row.top_models.length })
                  : t("共 {v0} 个模型", { v0: row.top_models.length })}
              </span>
            </div>
            <ul className="provider-model-list">
              {row.top_models.map((model) => (
                <li key={model.name} className="provider-model-item">
                  <span className="provider-model-name" title={model.name}>
                    <ModelLabel name={model.name} provider={row.provider} size={14} />
                  </span>
                  <span className="provider-model-bar" aria-hidden>
                    <i style={{ width: `${Math.max(2, displayedShare(model, basis) * 100)}%` }} />
                  </span>
                  <span className="provider-model-share">{(displayedShare(model, basis) * 100).toFixed(1)}%</span>
                  <span className="provider-model-tokens" title={formatTokens(displayedTokens(model, basis))}>
                    {formatCompact(displayedTokens(model, basis))}
                  </span>
                  <span className="provider-model-cost">
                    <span>{formatUsd(model.cost, model.unpriced)}</span>
                    {onSetPrice && canInlinePriceModel(model.name) ? (
                      <button
                        type="button"
                        className={model.unpriced ? "inline-price-btn is-unpriced" : "inline-price-btn"}
                        onClick={() =>
                          onSetPrice({ model: model.name, provider: row.provider || null })
                        }
                      >
                        {t("设置单价…")}
                      </button>
                    ) : null}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        ) : null}

        <BreakdownCallTable
          embedded
          filter={scopedFilter}
          revision={revision}
          onOpenConversation={onOpenConversation}
          onSetPrice={onSetPrice}
          onError={onError}
        />
      </div>
    </section>
  );
}
