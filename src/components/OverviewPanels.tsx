import { useState } from "react";
import type { ResolvedTheme } from "../hooks/useTheme";
import type { InlinePriceTarget } from "../lib/inlinePrice";
import type {
  BillingWindowsDto,
  CursorAccountUsageDto,
  Grain,
  NamedAmount,
  OfficialQuotaDto,
  OverviewDto,
  SeriesPoint,
  SessionRow,
} from "../types";
import { ActivityHeatmap } from "./ActivityHeatmap";
import { BillingWindows } from "./BillingWindows";
import { CollapsibleSection } from "./CollapsibleSection";
import { CursorOverviewPanel } from "./CursorOverviewPanel";
import { OfficialQuotaPanel } from "./OfficialQuotaPanel";
import { OverviewDetail } from "./OverviewDetail";
import { OverviewTrend } from "./OverviewTrend";
import { WeeklyWindows } from "./WeeklyWindows";
import { Button } from "./ui/Button";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { t } from "../i18n/index";

type QuotaHubTab = "official" | "billing" | "weekly" | "cursorAccount";

const QUOTA_HUB_EXPANDED_KEY = "mabiao:overview-quota-hub-expanded";

function loadQuotaHubExpanded(): boolean {
  try {
    return window.localStorage.getItem(QUOTA_HUB_EXPANDED_KEY) === "1";
  } catch {
    return false;
  }
}

export function OverviewPanels({
  showOfficial,
  showCursorAccount,
  showBilling,
  showWeekly,
  showTrend,
  showHeatmap,
  showDetail,
  officialQuota,
  officialQuotaError = null,
  cursorAccountUsage,
  billing,
  weeklyDays,
  weeklyCount,
  activeWindows,
  trend,
  models,
  heatmap,
  heatmapRange,
  heatmapWeeks,
  data,
  projects,
  sessions,
  grain,
  theme,
  onOfficialQuota,
  onRetryOfficialQuotaLoad,
  onQuotaError,
  onOpenQuotaSettings,
  onOpenCursor,
  onModelClick,
  onSetPrice,
  onGrain,
  onRangeSelect,
  onRangeBack,
  onOpenWorktime,
  onOpenConversations,
  onProjectClick,
  onSessionClick,
}: {
  showOfficial: boolean;
  showCursorAccount: boolean;
  showBilling: boolean;
  showWeekly: boolean;
  showTrend: boolean;
  showHeatmap: boolean;
  showDetail: boolean;
  officialQuota: OfficialQuotaDto | null;
  officialQuotaError?: string | null;
  cursorAccountUsage: CursorAccountUsageDto | null;
  billing: BillingWindowsDto | null;
  weeklyDays: number;
  weeklyCount: number;
  activeWindows: number;
  trend: SeriesPoint[];
  models: NamedAmount[];
  heatmap: SeriesPoint[];
  heatmapRange: { from: string; to: string };
  heatmapWeeks: number;
  data: OverviewDto;
  projects: NamedAmount[];
  sessions: SessionRow[];
  grain: Grain;
  theme: ResolvedTheme;
  onOfficialQuota: (value: OfficialQuotaDto) => void;
  onRetryOfficialQuotaLoad?: () => void | Promise<void>;
  onQuotaError: (error: unknown) => void;
  onOpenQuotaSettings?: (anchor: string) => void;
  onOpenCursor: () => void;
  onModelClick?: (model: string) => void;
  onSetPrice?: (target: InlinePriceTarget) => void;
  onGrain: (grain: Grain) => void;
  onRangeSelect?: (from: string, to: string) => void;
  onRangeBack?: () => void;
  onOpenWorktime?: (day: string) => void;
  onOpenConversations: () => void;
  onProjectClick?: (project: string) => void;
  onSessionClick?: (session: { id: string; source: string }) => void;
}) {
  const basis = useTokenDisplayBasis();
  const [expandedAll, setExpandedAll] = useState(loadQuotaHubExpanded);
  const [selectedTab, setSelectedTab] = useState<QuotaHubTab>("official");

  const quotaTabs: { id: QuotaHubTab; label: string; count?: number }[] = [];
  if (showOfficial) {
    quotaTabs.push({
      id: "official",
      label: t("官方额度"),
      count: officialQuota?.rows.length,
    });
  }
  if (showBilling) {
    quotaTabs.push({
      id: "billing",
      label: t("本机 5h 窗"),
      count: activeWindows > 0 ? activeWindows : undefined,
    });
  }
  if (showWeekly) {
    quotaTabs.push({
      id: "weekly",
      label: t("7 天滚动"),
      count: weeklyCount > 0 ? weeklyCount : undefined,
    });
  }
  if (showCursorAccount) {
    quotaTabs.push({ id: "cursorAccount", label: t("Cursor 账号") });
  }

  const activeTab: QuotaHubTab | null = quotaTabs.some((tab) => tab.id === selectedTab)
    ? selectedTab
    : (quotaTabs[0]?.id ?? null);

  function toggleExpandedAll() {
    setExpandedAll((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem(QUOTA_HUB_EXPANDED_KEY, next ? "1" : "0");
      } catch {
        // ignore storage errors
      }
      return next;
    });
  }

  function renderQuotaModule(id: QuotaHubTab) {
    if (id === "official") {
      return (
        <OfficialQuotaPanel
          key="official"
          data={officialQuota}
          loadError={officialQuotaError}
          onRetryLoad={onRetryOfficialQuotaLoad}
          onQuota={onOfficialQuota}
          onError={onQuotaError}
          onOpenSettings={onOpenQuotaSettings}
        />
      );
    }
    if (id === "cursorAccount") {
      return (
        <CursorOverviewPanel
          key="cursorAccount"
          data={cursorAccountUsage}
          onOpenCursor={onOpenCursor}
          onModelClick={onModelClick}
          onSetPrice={onSetPrice}
        />
      );
    }
    if (id === "billing") {
      return (
        <CollapsibleSection
          key="billing"
          sectionId="billing"
          title={t("本机估算窗口（5 小时）")}
          className="panel billing-panel"
          extra={
            <span className="muted">
              {t("按本机消耗记录时间戳估计，与官方额度不是同一口径 · 始终展示最近窗口，不受时间范围筛选影响")}
            </span>
          }
          collapsedSummary={
            activeWindows > 0 ? t("{v0} 个进行中窗口", { v0: activeWindows }) : t("当前没有进行中的窗口")
          }
        >
          <BillingWindows data={billing} />
        </CollapsibleSection>
      );
    }
    return (
      <CollapsibleSection
        key="weekly"
        sectionId="weekly"
        title={t("{v0} 天滚动用量", { v0: weeklyDays })}
        className="panel weekly-panel"
        extra={
          <span className="muted">
            {t("本机滚动")} {weeklyDays}
            {t("×24h，不是厂商周重置；Cursor 来自账号用量，费用按价目 / LiteLLM 估算，与官方额度不是同一口径")}
          </span>
        }
        collapsedSummary={t("{v0} 个 {v1} 天窗口", { v0: weeklyCount, v1: weeklyDays })}
      >
        <WeeklyWindows windows={billing?.weekly ?? []} windowDays={weeklyDays} />
      </CollapsibleSection>
    );
  }

  return (
    <>
      {quotaTabs.length > 0 ? (
        <section className="quota-hub">
          {quotaTabs.length > 1 ? (
            <div className="quota-hub-bar">
              <div className="quota-hub-tabs" role="tablist" aria-label={t("额度视图切换")}>
                {quotaTabs.map((tab) => {
                  const isActive = !expandedAll && tab.id === activeTab;
                  return (
                    <button
                      key={tab.id}
                      type="button"
                      role="tab"
                      aria-selected={isActive}
                      className={isActive ? "quota-hub-tab is-active" : "quota-hub-tab"}
                      onClick={() => {
                        setSelectedTab(tab.id);
                        if (expandedAll) {
                          toggleExpandedAll();
                        }
                      }}
                    >
                      <span>{tab.label}</span>
                      {tab.count != null && tab.count > 0 ? (
                        <span className="quota-hub-badge">{tab.count}</span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
              <Button variant="text" className="quota-hub-expand-btn" onClick={toggleExpandedAll}>
                {expandedAll ? t("仅看主标签") : t("全部展开")}
              </Button>
            </div>
          ) : null}
          <div className="quota-hub-body">
            {expandedAll
              ? quotaTabs.map((tab) => renderQuotaModule(tab.id))
              : activeTab
                ? renderQuotaModule(activeTab)
                : null}
          </div>
        </section>
      ) : null}
      {showTrend ? (
        <CollapsibleSection
          sectionId="trend"
          title={t("趋势与模型")}
          className="collapsible-trend"
          collapsedSummary={t("趋势 {v0} 点 · 模型 {v1} 个", { v0: trend.length, v1: models.length })}
        >
          <OverviewTrend
            trend={trend}
            models={models}
            totalTokens={displayedTokens(data, basis)}
            grain={grain}
            theme={theme}
            onGrain={onGrain}
            onRangeSelect={onRangeSelect}
            onRangeBack={onRangeBack}
            onModelClick={onModelClick}
            onSetPrice={onSetPrice}
          />
        </CollapsibleSection>
      ) : null}
      {showHeatmap ? (
        <CollapsibleSection
          sectionId="heatmap"
          title={t("活跃热力图")}
          className="panel heatmap-panel"
          extra={
            <span className="muted">
              {heatmap.some((point) => displayedTokens(point, basis) > 0)
                ? t("近 53 周 · 按日 Token · 点击打开当天时间线")
                : t("近 53 周暂无 Token")}
            </span>
          }
          collapsedSummary={t("{v0} 周热力图", { v0: heatmapWeeks })}
        >
          <ActivityHeatmap points={heatmap} range={heatmapRange} onDayClick={onOpenWorktime} />
        </CollapsibleSection>
      ) : null}
      {showDetail ? (
        <CollapsibleSection
          sectionId="detail"
          title={t("明细")}
          className="collapsible-detail"
          collapsedSummary={t("Token 统计 · Top 项目 · 最近会话")}
        >
          <OverviewDetail
            data={data}
            projects={projects}
            sessions={sessions}
            theme={theme}
            onOpenConversations={onOpenConversations}
            onProjectClick={onProjectClick}
            onSessionClick={onSessionClick}
          />
        </CollapsibleSection>
      ) : null}
    </>
  );
}
