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
import type { Filter, ProviderRow } from "../types";
import { BreakdownCallTable } from "./BreakdownCallTable";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { ModelLabel, VendorIcon } from "./VendorIcon";

export function ProviderDetailDrawer({
  row,
  titleId,
  bodyRef,
  headerActions,
  filter,
  revision,
  onApplyGlobalProvider,
  onOpenConversation,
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
  onError?: (error: unknown) => void;
}) {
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
            覆盖 {formatTokens(row.model_count)} 个模型 · {formatTokens(row.source_count)} 个来源 ·{" "}
            {formatTokens(row.session_count)} 个会话
          </p>
          {onApplyGlobalProvider ? (
            <Button
              variant="ghost"
              size="sm"
              disabled={alreadyScoped}
              onClick={() => onApplyGlobalProvider(row.provider)}
              title="将该接口写入顶部全局筛选，便于跨页面联动查看"
            >
              <Icon name="filter" size={12} />
              {alreadyScoped ? "已全局筛选" : "设为全局筛选"}
            </Button>
          ) : null}
        </div>
      </header>

      <div ref={bodyRef} className="side-drawer-body provider-drawer-body">
        <section className="provider-drawer-metrics" aria-label="接口指标摘要">
          <div className="provider-drawer-metric">
            <span>总 Token</span>
            <strong title={formatTokens(row.total_tokens)}>{formatCompact(row.total_tokens)}</strong>
            <small>占比 {(row.share * 100).toFixed(1)}%</small>
          </div>
          <div className="provider-drawer-metric">
            <span>费用</span>
            <strong>{formatUsd(row.cost, row.unpriced)}</strong>
            <small>{row.unpriced ? "含未配置单价" : "已全部计价"}</small>
          </div>
          <div className="provider-drawer-metric">
            <span>调用 / 会话</span>
            <strong>{formatTokens(row.call_count)}</strong>
            <small>{formatTokens(row.session_count)} 个会话</small>
          </div>
          <div className="provider-drawer-metric">
            <span>缓存命中率</span>
            <strong>{formatCacheHitRate(row.cache_hit_rate)}</strong>
            <small>缓存读 {formatCompact(row.cache_read_tokens)}</small>
          </div>
          <div className="provider-drawer-metric">
            <span>缓存省钱估算</span>
            <strong>
              {row.cache_savings_usd != null ? formatUsdAmount(row.cache_savings_usd) : "—"}
            </strong>
            <small>输入与缓存读差价</small>
          </div>
          <div className="provider-drawer-metric">
            <span>平均速度 / 首字</span>
            <strong>{formatTokensPerSecond(row.tokens_per_second)}</strong>
            <small>首字 {formatTtft(row.ttft_ms)}</small>
          </div>
        </section>

        {row.sources.length > 0 ? (
          <section className="provider-drawer-section">
            <div className="provider-drawer-section-head">
              <h3>调用来源</h3>
              <span className="muted">按 Token 降序</span>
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
              <h3>模型构成</h3>
              <span className="muted">
                {row.model_count > row.top_models.length
                  ? `共 ${row.model_count} 个模型，展示 Top ${row.top_models.length}`
                  : `共 ${row.top_models.length} 个模型`}
              </span>
            </div>
            <ul className="provider-model-list">
              {row.top_models.map((model) => (
                <li key={model.name} className="provider-model-item">
                  <span className="provider-model-name" title={model.name}>
                    <ModelLabel name={model.name} provider={row.provider} size={14} />
                  </span>
                  <span className="provider-model-bar" aria-hidden>
                    <i style={{ width: `${Math.max(2, model.share * 100)}%` }} />
                  </span>
                  <span className="provider-model-share">{(model.share * 100).toFixed(1)}%</span>
                  <span className="provider-model-tokens" title={formatTokens(model.total_tokens)}>
                    {formatCompact(model.total_tokens)}
                  </span>
                  <span className="provider-model-cost">
                    {formatUsd(model.cost, model.unpriced)}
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
          onError={onError}
        />
      </div>
    </section>
  );
}
