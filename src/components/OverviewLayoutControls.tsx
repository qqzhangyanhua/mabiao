import { useState, type ReactNode } from "react";
import { sourceLabel } from "../lib/format";
import {
  applyDetectedQuotaSources,
  applyFavoriteQuotaSources,
  isModuleVisible,
  isOfficialProviderVisible,
  isQuotaSourceVisible,
  OFFICIAL_QUOTA_PROVIDER_IDS,
  officialQuotaProviderLabel,
  OVERVIEW_MODULE_IDS,
  OVERVIEW_MODULE_LABELS,
  quotaSourceChipIds,
  setAllModulesVisible,
  setAllOfficialProvidersVisible,
  setAllQuotaSourcesVisible,
  setModuleVisible,
  setOfficialProviderVisible,
  setQuotaSourceVisible,
  type OverviewLayout,
} from "../lib/overviewLayout";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function OverviewLayoutControls({
  layout,
  hiddenOfficialProviders,
  onChange,
  onHiddenOfficialProvidersChange,
  detectedSources = [],
  presentSources = [],
}: {
  layout: OverviewLayout;
  hiddenOfficialProviders: readonly string[];
  onChange: (layout: OverviewLayout) => void;
  onHiddenOfficialProvidersChange: (hiddenProviders: string[]) => void;
  detectedSources?: string[];
  presentSources?: string[];
}) {
  const [showAllSources, setShowAllSources] = useState(false);
  const detected = new Set(detectedSources);
  const sourceIds = quotaSourceChipIds(presentSources, showAllSources);

  return (
    <div className="overview-layout-controls">
      <ToggleGroup
        title={t("概览模块")}
        note={t("关掉后首页不再展示该区块，数据仍会照常采集。")}
        actions={
          <>
            <Button
              variant="text"
              className="overview-layout-action"
              onClick={() => onChange(setAllModulesVisible(layout, true))}
            >
              {t("全部显示")}</Button>
            <Button
              variant="text"
              className="overview-layout-action"
              onClick={() => onChange(setAllModulesVisible(layout, false))}
            >
              {t("全部隐藏")}</Button>
          </>
        }
      >
        {OVERVIEW_MODULE_IDS.map((id) => (
          <ToggleChip
            key={id}
            label={t(OVERVIEW_MODULE_LABELS[id])}
            pressed={isModuleVisible(layout, id)}
            onToggle={() => onChange(setModuleVisible(layout, id, !isModuleVisible(layout, id)))}
          />
        ))}
      </ToggleGroup>
      <ToggleGroup
        title={t("官方额度中的账号")}
        note={t("同时影响首页官方额度区块和菜单栏额度面板。关掉后仍会采集，只是不展示。自定义提供商不在这里——要停用请去设置页那条自己的开关。")}
        actions={
          <>
            <Button
              variant="text"
              className="overview-layout-action"
              onClick={() => onHiddenOfficialProvidersChange(setAllOfficialProvidersVisible(true))}
            >
              {t("全部显示")}</Button>
            <Button
              variant="text"
              className="overview-layout-action"
              onClick={() => onHiddenOfficialProvidersChange(setAllOfficialProvidersVisible(false))}
            >
              {t("全部隐藏")}</Button>
          </>
        }
      >
        {OFFICIAL_QUOTA_PROVIDER_IDS.map((id) => {
          const visible = isOfficialProviderVisible(hiddenOfficialProviders, id);
          return (
            <ToggleChip
              key={id}
              icon={<SourceIcon source={id} size={14} />}
              label={officialQuotaProviderLabel(id)}
              pressed={visible}
              onToggle={() =>
                onHiddenOfficialProvidersChange(
                  setOfficialProviderVisible(hiddenOfficialProviders, id, !visible),
                )
              }
            />
          );
        })}
      </ToggleGroup>
      <ToggleGroup
        title={t("额度模块中的来源")}
        note={t("只影响本机估算窗口和滚动用量里的行，不是官方额度。")}
        actions={
          <>
            <Button
              variant="text"
              className="overview-layout-action"
              onClick={() => onChange(setAllQuotaSourcesVisible(layout, true))}
            >
              {t("全部显示")}</Button>
            <Button
              variant="text"
              className="overview-layout-action"
              disabled={detectedSources.length === 0}
              onClick={() => onChange(applyDetectedQuotaSources(layout, detectedSources))}
            >
              {t("仅已检测")}</Button>
            <Button
              variant="text"
              className="overview-layout-action"
              onClick={() => onChange(applyFavoriteQuotaSources(layout))}
            >
              {t("常用：Codex / Claude / Cursor")}</Button>
            <Button
              variant="text"
              className="overview-layout-action"
              onClick={() => onChange(setAllQuotaSourcesVisible(layout, false))}
            >
              {t("全部隐藏")}</Button>
          </>
        }
      >
        {sourceIds.map((id) => (
          <ToggleChip
            key={id}
            icon={<SourceIcon source={id} size={14} />}
            label={sourceLabel(id)}
            pressed={isQuotaSourceVisible(layout, id)}
            badge={detected.has(id) ? t("已检测") : undefined}
            onToggle={() =>
              onChange(setQuotaSourceVisible(layout, id, !isQuotaSourceVisible(layout, id)))
            }
          />
        ))}
      </ToggleGroup>
      {presentSources.length > 0 ? (
        <div className="overview-layout-source-more">
          <Button
            variant="text"
            className="overview-layout-action"
            onClick={() => setShowAllSources((prev) => !prev)}
          >
            {showAllSources ? t("只看来源有数据的项") : t("显示全部来源")}
          </Button>
        </div>
      ) : null}
    </div>
  );
}

function ToggleGroup({
  title,
  note,
  actions,
  children,
}: {
  title: string;
  note: string;
  actions: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="overview-layout-group">
      <div className="overview-layout-group-head">
        <div>
          <h3>{title}</h3>
          <p className="panel-note">{note}</p>
        </div>
        <div className="row-actions">{actions}</div>
      </div>
      <div className="overview-layout-chips">{children}</div>
    </div>
  );
}

function ToggleChip({
  label,
  icon,
  pressed,
  badge,
  onToggle,
}: {
  label: string;
  icon?: ReactNode;
  pressed: boolean;
  badge?: string;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      className={["layout-toggle", pressed ? "is-on" : "is-off"].join(" ")}
      aria-pressed={pressed}
      onClick={onToggle}
    >
      {icon}
      <span>{label}</span>
      {badge ? <em>{badge}</em> : null}
    </button>
  );
}
