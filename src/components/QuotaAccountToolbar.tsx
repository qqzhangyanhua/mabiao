import { Icon } from "../icons";
import { officialQuotaProviderLabel } from "../lib/overviewLayout";
import type { QuotaCardSortMode, QuotaPlatformFacet } from "../lib/quotaAccountCards";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function QuotaAccountToolbar({
  query,
  sortBy,
  busy,
  refreshingAll,
  alertsEnabled,
  settingsDrawerOpen,
  facets,
  activePlatform,
  cardCount,
  onQuery,
  onSort,
  onPlatform,
  onAdd,
  onRefreshAll,
  onToggleSettingsDrawer,
}: {
  query: string;
  sortBy: QuotaCardSortMode;
  busy: boolean;
  refreshingAll: boolean;
  alertsEnabled: boolean;
  settingsDrawerOpen: boolean;
  facets: readonly QuotaPlatformFacet[];
  activePlatform: string;
  cardCount: number;
  onQuery: (value: string) => void;
  onSort: (value: QuotaCardSortMode) => void;
  onPlatform: (value: string) => void;
  onAdd: () => void;
  onRefreshAll?: () => void;
  onToggleSettingsDrawer?: () => void;
}) {
  return (
    <>
      <div className="quota-board-toolbar">
        <div className="quota-board-search">
          <Icon name="search" size={14} />
          <input
            value={query}
            aria-label={t("搜索额度账号")}
            placeholder={t("搜索账号、邮箱或平台…")}
            onChange={(event) => onQuery(event.target.value)}
          />
        </div>
        <select
          className="quota-board-sort"
          aria-label={t("排序方式")}
          value={sortBy}
          onChange={(event) => onSort(event.target.value as QuotaCardSortMode)}
        >
          <option value="default">{t("默认排序")}</option>
          <option value="headroom_desc">{t("剩余额度最充裕")}</option>
          <option value="used_desc">{t("已用比例最高")}</option>
          <option value="reset_asc">{t("最快重置优先")}</option>
        </select>
        <div className="quota-board-actions">
          <Button variant="accent" disabled={busy} onClick={onAdd}>
            {t("+ 添加账号")}
          </Button>
          {onRefreshAll ? (
            <Button disabled={busy || refreshingAll} onClick={onRefreshAll}>
              {refreshingAll ? t("刷新中…") : t("刷新全部")}
            </Button>
          ) : null}
          {onToggleSettingsDrawer ? (
            <Button aria-expanded={settingsDrawerOpen} onClick={onToggleSettingsDrawer}>
              {alertsEnabled ? t("告警与 Hook（已开）") : t("告警与 Hook")}
            </Button>
          ) : null}
        </div>
      </div>

      <div className="quota-board-facets" role="tablist" aria-label={t("按平台筛选账号")}>
        <button
          type="button"
          role="tab"
          aria-selected={activePlatform === "all"}
          className={activePlatform === "all" ? "quota-facet-pill is-active" : "quota-facet-pill"}
          onClick={() => onPlatform("all")}
        >
          <span>{t("全部")}</span>
          <span className="quota-facet-count">{cardCount}</span>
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
              onClick={() => onPlatform(facet.provider)}
            >
              <SourceIcon source={facet.provider} size={13} />
              <span>{t(facet.label)}</span>
              <span className="quota-facet-count">{facet.count}</span>
            </button>
          );
        })}
        <button
          type="button"
          className="quota-facet-pill"
          aria-label={
            activePlatform === "all"
              ? t("添加新平台账号")
              : t("添加 {v0} 账号", { v0: officialQuotaProviderLabel(activePlatform) })
          }
          title={
            activePlatform === "all"
              ? t("添加新账号")
              : t("添加 {v0} 账号", { v0: officialQuotaProviderLabel(activePlatform) })
          }
          disabled={busy}
          onClick={onAdd}
        >
          +
        </button>
      </div>
    </>
  );
}
