import { useMemo } from "react";
import type { ResolvedTheme } from "../hooks/useTheme";
import { t, useI18n } from "../i18n/index";
import {
  TOOL_CATEGORY_META,
  TOOL_CATEGORY_ORDER,
  toolCategoryLabel,
  toolCategoryTrendOption,
  topToolsBarOption,
} from "../lib/behaviorPortrait";
import { formatTokens, sourceLabel } from "../lib/format";
import type {
  BehaviorToolCategory,
  BehaviorToolCategoryTotalDto,
  BehaviorToolWeekDto,
  BehaviorTopSkillDto,
  BehaviorTopToolDto,
} from "../types";
import { ExportableChart } from "./ExportableChart";

export function BehaviorToolsSection({
  totalToolCalls,
  topTools,
  toolCategories,
  toolTrendWeeks,
  topSkills,
  theme,
}: {
  totalToolCalls: number;
  topTools: BehaviorTopToolDto[];
  toolCategories: BehaviorToolCategoryTotalDto[];
  toolTrendWeeks: BehaviorToolWeekDto[];
  topSkills: BehaviorTopSkillDto[];
  theme: ResolvedTheme;
}) {
  const { locale } = useI18n();
  const activeCategories = useMemo<BehaviorToolCategory[]>(() => {
    const present = new Set(toolCategories.map((item) => item.category));
    return TOOL_CATEGORY_ORDER.filter((category) => present.has(category));
  }, [toolCategories]);

  const topToolsOption = useMemo(() => {
    void locale;
    return topToolsBarOption(topTools, theme);
  }, [topTools, theme, locale]);
  const trendOption = useMemo(() => {
    void locale;
    return toolCategoryTrendOption(toolTrendWeeks, activeCategories, theme);
  }, [toolTrendWeeks, activeCategories, theme, locale]);
  const hasTrendCalls = toolTrendWeeks.some((week) => week.total_calls > 0);
  const topToolsHeight = Math.max(220, topTools.length * 26 + 32);

  return (
    <>
      <div className="portrait-tools-grid">
        <section className="panel">
          <div className="panel-head">
            <div>
              <h2>{t("全来源 Top Tools")}</h2>
              <p className="panel-note">
                {t("共 {v0} 次调用，按 9 大工具类别着色，仅统计已索引会话。", {
                  v0: formatTokens(totalToolCalls),
                })}
              </p>
            </div>
          </div>

          {toolCategories.length > 0 && (
            <div className="portrait-cat-legend" aria-label={t("工具类别汇总")}>
              {toolCategories.map((item) => (
                <span key={item.category} className="portrait-cat-chip">
                  <span
                    className="portrait-cat-dot"
                    style={{ backgroundColor: TOOL_CATEGORY_META[item.category].color }}
                    aria-hidden="true"
                  />
                  <span>{toolCategoryLabel(item.category)}</span>
                  <span className="portrait-cat-count">{formatTokens(item.call_count)}</span>
                </span>
              ))}
            </div>
          )}

          {topTools.length === 0 ? (
            <p className="portrait-empty">{t("当前筛选的已索引会话里没有记录到工具调用。")}</p>
          ) : (
            <ExportableChart
              option={topToolsOption}
              style={{ height: topToolsHeight }}
              filename="behavior-top-tools"
            />
          )}
        </section>

        <section className="panel">
          <div className="panel-head">
            <div>
              <h2>{t("Top Skills")}</h2>
              <p className="panel-note">{t("统计已索引会话中读取或触发的技能调用。")}</p>
            </div>
          </div>

          {topSkills.length === 0 ? (
            <p className="portrait-empty">{t("当前筛选的已索引会话里没有记录到技能调用。")}</p>
          ) : (
            <ol className="portrait-skill-list">
              {topSkills.map((skill, index) => (
                <li key={skill.name} className="portrait-skill-row">
                  <span className="portrait-skill-rank">{index + 1}</span>
                  <div className="portrait-skill-main">
                    <span className="portrait-skill-name">{skill.name}</span>
                    <span className="portrait-skill-sources">
                      {skill.sources.map((src) => sourceLabel(src)).join(" · ")}
                    </span>
                  </div>
                  <div className="portrait-skill-metrics">
                    <strong>{t("{v0} 次", { v0: formatTokens(skill.call_count) })}</strong>
                    <span>{t("{v0} 场会话", { v0: formatTokens(skill.session_count) })}</span>
                  </div>
                </li>
              ))}
            </ol>
          )}
        </section>
      </div>

      <section className="panel">
        <div className="panel-head">
          <div>
            <h2>{t("近 16 周工具分类趋势")}</h2>
            <p className="panel-note">{t("按周堆叠 9 大工具类别调用次数，仅含已索引会话。")}</p>
          </div>
        </div>
        {!hasTrendCalls ? (
          <p className="portrait-empty">{t("当前筛选下暂无已索引的工具调用趋势。")}</p>
        ) : (
          <ExportableChart
            option={trendOption}
            style={{ height: 260 }}
            filename="behavior-tool-trend-16w"
          />
        )}
      </section>
    </>
  );
}
