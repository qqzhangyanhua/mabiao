import { useEffect, useMemo, useState, type KeyboardEvent } from "react";
import type { ThemeMode } from "../hooks/useTheme";
import type { OverviewLayout } from "../lib/overviewLayout";
import { hashForTab, SETTINGS_TABS, tabFromHash } from "../lib/settingsTabs";
import type { SettingsTabId } from "../lib/type";
import { Icon } from "../icons";
import type {
  BudgetConfig,
  BudgetStatusDto,
  IngestIssue,
  IngestReport,
  OfficialQuotaDto,
  PriceTable,
  SourceDiagnostic,
} from "../types";
import { AppearanceSettingsPanel } from "./AppearanceSettingsPanel";
import { NetworkSettingsPanel } from "./NetworkSettingsPanel";
import { BackupPanel } from "./BackupPanel";
import { ConversationIndexPanel } from "./ConversationIndexPanel";
import { BudgetPanel } from "./BudgetPanel";
import { CursorAccountSettingsPanel } from "./CursorAccountSettingsPanel";
import { CustomQuotaProviderPanel } from "./CustomQuotaProviderPanel";
import { LiteLlmSnapshotPanel } from "./LiteLlmSnapshotPanel";
import { OfficialQuotaSettingsPanel } from "./OfficialQuotaSettingsPanel";
import { OverviewLayoutPanel } from "./OverviewLayoutPanel";
import { PriceConfigPanel } from "./PriceConfigPanel";
import { PricePresetPanel } from "./PricePresetPanel";
import { AutoPushPanel } from "./AutoPushPanel";
import { PushRedactionPanel } from "./PushRedactionPanel";
import { RemoteServerPanel } from "./RemoteServerPanel";
import { ScanPathPanel } from "./ScanPathPanel";
import { SourceDiagnosticsPanel } from "./SourceDiagnosticsPanel";
import { TerminalSettingsPanel } from "./TerminalSettingsPanel";
import { UnpricedDiagnosisPanel } from "./UnpricedDiagnosisPanel";
import { WorkNotesEnginePanel } from "./WorkNotesEnginePanel";
import type { SettingsTabIcon } from "./type";
import { t } from "../i18n/index";

const TAB_ICONS: SettingsTabIcon = {
  general: "monitor",
  sources: "source",
  quota: "cost",
  pricing: "tokens",
  cursor: "cursor",
};

type SettingsSectionEntry = {
  anchor: string;
  tab: SettingsTabId;
  title: string;
  keywords: string;
};

const SETTINGS_SECTIONS: readonly SettingsSectionEntry[] = [
  { anchor: "settings-appearance", tab: "general", title: "通用", keywords: "外观 主题 深色 浅色 语言 刷新 theme dark light language refresh" },
  { anchor: "settings-terminal", tab: "general", title: "会话终端", keywords: "终端 恢复 命令行 terminal shell resume" },
  { anchor: "settings-overview", tab: "general", title: "概览显示", keywords: "概览 卡片 布局 隐藏 overview layout" },
  { anchor: "settings-network", tab: "general", title: "网络代理与证书", keywords: "网络 代理 证书 proxy https certificate" },
  { anchor: "settings-remote-server", tab: "general", title: "远程服务", keywords: "远程 服务器 登录 同步 remote server login" },
  { anchor: "settings-push-redaction", tab: "general", title: "推送脱敏", keywords: "脱敏 隐私 打码 推送 redaction privacy push" },
  { anchor: "settings-auto-push", tab: "general", title: "每日自动推送", keywords: "自动推送 定时 每日 auto push schedule" },
  { anchor: "settings-scan-paths", tab: "sources", title: "扫描路径", keywords: "路径 目录 扫描 path folder scan" },
  { anchor: "settings-diagnostics", tab: "sources", title: "数据源健康", keywords: "诊断 重建 归档 健康 diagnostics rebuild" },
  { anchor: "settings-conversation-index", tab: "sources", title: "对话索引", keywords: "全文 索引 对话 index search" },
  { anchor: "settings-work-notes-engines", tab: "sources", title: "纪要引擎", keywords: "工作纪要 引擎 cli 摘要 work notes engine" },
  { anchor: "settings-backup", tab: "sources", title: "数据备份与恢复", keywords: "备份 恢复 导出 导入 backup restore" },
  { anchor: "settings-official-quota", tab: "quota", title: "官方额度与多账号", keywords: "额度 多账号 claude codex gemini quota account" },
  { anchor: "settings-custom-quota", tab: "quota", title: "自定义提供商", keywords: "自定义 提供商 额度 接口 custom provider" },
  { anchor: "settings-budget", tab: "pricing", title: "预算与提醒", keywords: "预算 阈值 提醒 美元 budget alert" },
  { anchor: "settings-litellm", tab: "pricing", title: "LiteLLM 价目快照", keywords: "litellm 价格 快照 同步 snapshot" },
  { anchor: "settings-unpriced", tab: "pricing", title: "未定价诊断", keywords: "未定价 缺失 单价 unpriced" },
  { anchor: "settings-presets", tab: "pricing", title: "从预设导入单价", keywords: "预设 导入 单价 preset price" },
  { anchor: "settings-prices", tab: "pricing", title: "单价配置", keywords: "单价 费率 别名 模型 price rate alias" },
  { anchor: "settings-cursor-account", tab: "cursor", title: "Cursor 账号用量", keywords: "cursor 账号 缓存 同步 account usage" },
];

export function Settings({
  prices,
  diagnostics,
  ingestReport,
  conversationIssues,
  rebuilding,
  purging,
  operationBusy,
  observedModels,
  budgetStatus,
  savingBudget,
  restoreRevision,
  pricingRevision,
  themeMode,
  autoRefresh,
  cursorAccountAutoRefresh,
  cursorAccountRefreshError,
  onChange,
  onSave,
  onRebuild,
  onPurgeArchived,
  onScanPathsSaved,
  onPriceSnapshotChanged,
  onBackupRestored,
  onClearCursorAccountUsage,
  onSaveBudget,
  officialQuota,
  onOfficialQuota,
  onQuotaError,
  overviewLayout,
  onOverviewLayoutChange,
  onHiddenOfficialProvidersChange,
  onThemeModeChange,
  onAutoRefreshChange,
  onCursorAccountAutoRefreshChange,
}: {
  prices: PriceTable;
  diagnostics: SourceDiagnostic[];
  ingestReport: IngestReport | null;
  conversationIssues: IngestIssue[];
  rebuilding: string | null;
  purging: string | null;
  operationBusy: boolean;
  observedModels: string[];
  budgetStatus: BudgetStatusDto | null;
  savingBudget: boolean;
  restoreRevision: number;
  pricingRevision: number;
  themeMode: ThemeMode;
  autoRefresh: string;
  cursorAccountAutoRefresh: boolean;
  cursorAccountRefreshError: string | null;
  onChange: (prices: PriceTable) => void;
  onSave: (prices?: PriceTable) => void | Promise<void>;
  onRebuild: (source: string | null) => void;
  onPurgeArchived: (source: string | null) => void;
  onScanPathsSaved: () => void;
  onPriceSnapshotChanged: () => void;
  onBackupRestored: () => void;
  onClearCursorAccountUsage: () => Promise<void>;
  onSaveBudget: (config: BudgetConfig) => void;
  officialQuota: OfficialQuotaDto | null;
  onOfficialQuota: (value: OfficialQuotaDto) => void;
  onQuotaError: (error: unknown) => void;
  overviewLayout: OverviewLayout;
  onOverviewLayoutChange: (layout: OverviewLayout) => void;
  onHiddenOfficialProvidersChange: (hiddenProviders: string[]) => void;
  onThemeModeChange: (mode: ThemeMode) => void;
  onAutoRefreshChange: (value: string) => void;
  onCursorAccountAutoRefreshChange: (value: boolean) => void;
}) {
  const detectedSources = diagnostics.filter((row) => row.detected).map((row) => row.source);
  const [tab, setTab] = useState<SettingsTabId>(() => tabFromHash(window.location.hash));
  const [anchor, setAnchor] = useState<string | null>(() => {
    const hash = window.location.hash.replace(/^#/, "");
    return hash.startsWith("settings-") ? hash : null;
  });
  const [prefillKey, setPrefillKey] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const normalizedSearch = search.trim().toLowerCase();

  const tabLabelMap = useMemo(
    () => new Map(SETTINGS_TABS.map((item) => [item.id, item.label])),
    [],
  );

  const searchMatches = useMemo(() => {
    if (!normalizedSearch) return [];
    const tokens = normalizedSearch.split(/\s+/).filter(Boolean);
    return SETTINGS_SECTIONS.filter((entry) => {
      const tabLabel = tabLabelMap.get(entry.tab) ?? "";
      const haystack = `${entry.title} ${t(entry.title)} ${tabLabel} ${t(tabLabel)} ${entry.keywords}`.toLowerCase();
      return tokens.every((token) => haystack.includes(token));
    });
  }, [normalizedSearch, tabLabelMap]);

  const matchCountByTab = useMemo(() => {
    const counts = new Map<SettingsTabId, number>();
    for (const item of searchMatches) {
      counts.set(item.tab, (counts.get(item.tab) ?? 0) + 1);
    }
    return counts;
  }, [searchMatches]);

  const currentTabSections = useMemo(
    () => SETTINGS_SECTIONS.filter((entry) => entry.tab === tab),
    [tab],
  );

  useEffect(() => {
    function applyHash() {
      const hash = window.location.hash.replace(/^#/, "");
      setTab(tabFromHash(hash));
      setAnchor(hash.startsWith("settings-") ? hash : null);
    }
    window.addEventListener("hashchange", applyHash);
    applyHash();
    return () => window.removeEventListener("hashchange", applyHash);
  }, []);

  useEffect(() => {
    if (!anchor) {
      return;
    }
    document.getElementById(anchor)?.scrollIntoView({ block: "start" });
  }, [tab, anchor]);

  function selectTab(id: SettingsTabId) {
    setTab(id);
    setAnchor(null);
    const next = hashForTab(id);
    if (window.location.hash.replace(/^#/, "") !== next) {
      window.history.replaceState(null, "", `#${next}`);
    }
    document.querySelector("main.main")?.scrollTo({ top: 0 });
  }

  function jumpToSection(entry: SettingsSectionEntry) {
    setSearch("");
    setTab(entry.tab);
    setAnchor(entry.anchor);
    if (window.location.hash.replace(/^#/, "") !== entry.anchor) {
      window.history.replaceState(null, "", `#${entry.anchor}`);
    }
    requestAnimationFrame(() => {
      document.getElementById(entry.anchor)?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  }

  function onTabListKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    const isNext = event.key === "ArrowRight" || event.key === "ArrowDown";
    const isPrev = event.key === "ArrowLeft" || event.key === "ArrowUp";
    if (!isNext && !isPrev) {
      return;
    }
    const index = SETTINGS_TABS.findIndex((item) => item.id === tab);
    if (index < 0) {
      return;
    }
    event.preventDefault();
    const delta = isNext ? 1 : -1;
    const next = SETTINGS_TABS[(index + delta + SETTINGS_TABS.length) % SETTINGS_TABS.length];
    selectTab(next.id);
    event.currentTarget
      .querySelector<HTMLButtonElement>(`[data-settings-tab="${next.id}"]`)
      ?.focus();
  }

  return (
    <div className="settings-layout">
      <aside className="settings-sidebar" aria-label={t("设置分类导航")}>
        <div className="settings-search">
          <Icon name="search" size={13} className="settings-search-ico" />
          <input
            type="search"
            className="settings-search-input"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            placeholder={t("搜索设置项…")}
            aria-label={t("搜索设置项…")}
          />
          {search ? (
            <button
              type="button"
              className="settings-search-clear"
              aria-label={t("清除搜索")}
              onClick={() => setSearch("")}
            >
              <Icon name="close" size={12} />
            </button>
          ) : null}
        </div>
        <div
          className="settings-tabs"
          role="tablist"
          aria-label={t("设置分类")}
          onKeyDown={onTabListKeyDown}
        >
          {SETTINGS_TABS.map((item) => {
            const active = item.id === tab;
            const matchCount = normalizedSearch ? matchCountByTab.get(item.id) ?? 0 : 0;
            return (
              <button
                key={item.id}
                type="button"
                role="tab"
                data-settings-tab={item.id}
                id={`settings-tab-${item.id}`}
                aria-selected={active}
                aria-controls={`settings-panel-${item.id}`}
                tabIndex={active ? 0 : -1}
                className={active ? "settings-tab active" : "settings-tab"}
                onClick={() => {
                  setSearch("");
                  selectTab(item.id);
                }}
              >
                <Icon name={TAB_ICONS[item.id]} size={14} />
                <span className="settings-tab-label">{t(item.label)}</span>
                {matchCount > 0 ? <span className="settings-tab-badge">{matchCount}</span> : null}
              </button>
            );
          })}
        </div>
        {!normalizedSearch && currentTabSections.length > 1 ? (
          <nav className="settings-outline" aria-label={t("设置分类")}>
            {currentTabSections.map((entry) => (
              <button
                key={entry.anchor}
                type="button"
                className={`settings-outline-item${anchor === entry.anchor ? " is-active" : ""}`}
                onClick={() => jumpToSection(entry)}
              >
                {t(entry.title)}
              </button>
            ))}
          </nav>
        ) : null}
      </aside>
      <div
        role="tabpanel"
        id={`settings-panel-${tab}`}
        aria-labelledby={`settings-tab-${tab}`}
        className="settings-main stack"
      >
        {normalizedSearch ? (
          <section className="panel settings-search-panel">
            {searchMatches.length === 0 ? (
              <div className="settings-search-empty">
                <span>{t("未找到匹配的设置项")}</span>
                <button type="button" className="ghost-btn ghost-btn-sm" onClick={() => setSearch("")}>
                  {t("清除搜索")}
                </button>
              </div>
            ) : (
              <div className="settings-search-results">
                {searchMatches.map((entry) => {
                  const tabLabel = tabLabelMap.get(entry.tab) ?? entry.tab;
                  return (
                    <button
                      key={entry.anchor}
                      type="button"
                      className="settings-search-hit"
                      onClick={() => jumpToSection(entry)}
                    >
                      <span className="settings-search-hit-cat">
                        <Icon name={TAB_ICONS[entry.tab]} size={12} />
                        {t(tabLabel)}
                      </span>
                      <strong className="settings-search-hit-title">{t(entry.title)}</strong>
                      <Icon name="chevron" size={12} className="settings-search-hit-arrow flip" />
                    </button>
                  );
                })}
              </div>
            )}
          </section>
        ) : null}
        {tab === "general" ? (
          <>
            <AppearanceSettingsPanel
              themeMode={themeMode}
              autoRefresh={autoRefresh}
              onThemeModeChange={onThemeModeChange}
              onAutoRefreshChange={onAutoRefreshChange}
            />
            <TerminalSettingsPanel />
            <OverviewLayoutPanel
              layout={overviewLayout}
              hiddenOfficialProviders={officialQuota?.hidden_providers ?? []}
              detectedSources={detectedSources}
              presentSources={detectedSources}
              onChange={onOverviewLayoutChange}
              onHiddenOfficialProvidersChange={onHiddenOfficialProvidersChange}
            />
            <NetworkSettingsPanel />
            <RemoteServerPanel />
            <PushRedactionPanel />
            <AutoPushPanel />
          </>
        ) : null}
        {tab === "sources" ? (
          <>
            <ScanPathPanel
              key={restoreRevision}
              operationBusy={operationBusy}
              onSaved={onScanPathsSaved}
            />
            <SourceDiagnosticsPanel
              diagnostics={diagnostics}
              ingestReport={ingestReport}
              conversationIssues={conversationIssues}
              rebuilding={rebuilding}
              purging={purging}
              operationBusy={operationBusy}
              onRebuild={onRebuild}
              onPurgeArchived={onPurgeArchived}
            />
            <ConversationIndexPanel />
            <WorkNotesEnginePanel />
            <BackupPanel onRestored={onBackupRestored} />
          </>
        ) : null}
        {tab === "quota" ? (
          <>
            <OfficialQuotaSettingsPanel
              key={restoreRevision}
              quota={officialQuota}
              onQuota={onOfficialQuota}
              onError={onQuotaError}
            />
            <CustomQuotaProviderPanel key={restoreRevision} onQuota={onOfficialQuota} />
          </>
        ) : null}
        {tab === "pricing" ? (
          <>
            <BudgetPanel status={budgetStatus} saving={savingBudget} onSave={onSaveBudget} />
            <LiteLlmSnapshotPanel key={restoreRevision} onRefreshed={onPriceSnapshotChanged} />
            <UnpricedDiagnosisPanel
              key={`${restoreRevision}-${pricingRevision}`}
              prices={prices}
              onChange={onChange}
              onPrefillHighlight={setPrefillKey}
            />
            <PricePresetPanel prices={prices} observedModels={observedModels} onChange={onChange} />
            <PriceConfigPanel
              prices={prices}
              highlightKey={prefillKey}
              onChange={onChange}
              onSave={(next) => {
                void Promise.resolve(onSave(next)).finally(() => {
                  setPrefillKey(null);
                });
              }}
            />
          </>
        ) : null}
        {tab === "cursor" ? (
          <CursorAccountSettingsPanel
            autoRefresh={cursorAccountAutoRefresh}
            autoRefreshError={cursorAccountRefreshError}
            onAutoRefreshChange={onCursorAccountAutoRefreshChange}
            onClearCache={onClearCursorAccountUsage}
          />
        ) : null}
      </div>
    </div>
  );
}
