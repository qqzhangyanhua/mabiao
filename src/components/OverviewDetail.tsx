import { useMemo, useState } from "react";
import { openDimensionColor } from "../lib/chartColors";
import { chartPalette, donutOption } from "../lib/chartTheme";
import { costComposition } from "../lib/costComposition";
import { sourceLabel, formatCompact, formatUsdAmount, projectLabel, relativeTime } from "../lib/format";
import type { ResolvedTheme } from "../hooks/useTheme";
import type { NamedAmount, OverviewDto, SessionRow } from "../types";
import { DonutChart } from "./DonutChart";
import { EmptyState } from "./EmptyState";
import { LegendRow } from "./Kpi";
import { SourceIcon } from "./SourceIcon";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { ModelLabel } from "./VendorIcon";
import { useI18n, t } from "../i18n/index";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import { displayedTokens } from "../lib/tokenDisplayBasis";

const COST_MIX_OPTIONS = [
  { value: "tokens", label: "Token" },
  { value: "cost", label: "费用" },
] as const;

export function OverviewDetail({
  data,
  projects,
  sessions,
  theme,
  onOpenConversations,
  onProjectClick,
  onSessionClick,
}: {
  data: OverviewDto;
  projects: NamedAmount[];
  sessions: SessionRow[];
  theme: ResolvedTheme;
  onOpenConversations: () => void;
  onProjectClick?: (project: string) => void;
  onSessionClick?: (session: { id: string; source: string }) => void;
}) {
  const { locale } = useI18n();
  const basis = useTokenDisplayBasis();
  const [mix, setMix] = useState<"tokens" | "cost">("tokens");
  const palette = chartPalette(theme);
  const tokenItems = useMemo(
    () => [
      { name: t("输入 Token"), value: data.input_tokens, color: palette.input },
      { name: t("输出 Token"), value: data.output_tokens, color: palette.output },
      { name: t("缓存读"), value: data.cache_read_tokens, color: palette.cacheRead },
      { name: t("缓存写"), value: data.cache_creation_tokens, color: palette.cacheCreation },
      { name: t("推理 Token"), value: data.reasoning_tokens, color: palette.reasoning },
    ],
    [
      data.input_tokens,
      data.output_tokens,
      data.cache_read_tokens,
      data.cache_creation_tokens,
      data.reasoning_tokens,
      palette.input,
      palette.output,
      palette.cacheRead,
      palette.cacheCreation,
      palette.reasoning, locale,
    ],
  );
  const tokenOption = useMemo(() => donutOption(tokenItems, theme), [tokenItems, theme, locale]);

  const recent = useMemo(
    () => [...sessions].sort((a, b) => b.ended_at.localeCompare(a.ended_at)).slice(0, 8),
    [sessions],
  );
  const topProjects = [...projects]
    .sort((a, b) => displayedTokens(b, basis) - displayedTokens(a, basis))
    .slice(0, 5);
  const maxProject = topProjects[0] ? displayedTokens(topProjects[0], basis) : 1;
  const tokenTotal = formatCompact(data.total_tokens);
  const sliceTotal = tokenItems.reduce((sum, item) => sum + item.value, 0);
  const sliceShare = (value: number) =>
    sliceTotal === 0 ? 0 : (value / sliceTotal) * 100;

  return (
    <section className="dash-bottom">
      <article className="panel">
        <div className="panel-head">
          <h2>{t("Token 使用统计")}</h2>
          <Segmented
            value={mix}
            options={COST_MIX_OPTIONS}
            ariaLabel="Token 与费用构成"
            onChange={setMix}
          />
        </div>
        {mix === "tokens" ? (
          <div className="donut-wrap">
            <DonutChart option={tokenOption} centerValue={tokenTotal} />
            <div className="legend-col is-dense">
              {tokenItems.map((item) => (
                <LegendRow
                  key={item.name}
                  color={item.color}
                  label={item.name}
                  value={formatCompact(item.value)}
                  extra={`${sliceShare(item.value).toFixed(1)}%`}
                />
              ))}
            </div>
          </div>
        ) : (
          <CostCompositionPanel data={data} theme={theme} />
        )}
      </article>
      <article className="panel">
        <div className="panel-head">
          <h2>{t("Top 5 项目")}</h2>
          <span className="muted">{t("按 Token 使用量")}</span>
        </div>
        <ol className="rank-list">
          {topProjects.map((row, index) => (
            <li key={row.name}>
              <span className="rank">{index + 1}</span>
              <button
                type="button"
                className="rank-name rank-link"
                title={t("筛选项目 {v0}", { v0: projectLabel(row.name) })}
                onClick={() => onProjectClick?.(row.name)}
              >
                {projectLabel(row.name)}
              </button>
              <span className="rank-bar">
                <i
                  style={{
                    width: `${(displayedTokens(row, basis) / Math.max(maxProject, 1)) * 100}%`,
                    background: openDimensionColor("project", row.name),
                  }}
                />
              </span>
              <span className="rank-val">{formatCompact(displayedTokens(row, basis))}</span>
            </li>
          ))}
          {topProjects.length === 0 ? (
            <li className="empty">
              <EmptyState compact icon="project" title={t("暂无项目数据")} />
            </li>
          ) : null}
        </ol>
      </article>
      <article className="panel">
        <div className="panel-head">
          <h2>{t("最近会话")}</h2>
          <Button variant="text" onClick={onOpenConversations}>
            {t("查看全部")}</Button>
        </div>
        <ul className="session-list">
          {recent.map((row) => (
            <li key={`${row.source}-${row.session_id}`}>
              <button
                type="button"
                className="sess-open"
                onClick={() => onSessionClick?.({ id: row.session_id, source: row.source })}
              >
                <SourceIcon source={row.source} size={16} />
                <div className="sess-main">
                  <div className="sess-title">{projectLabel(row.project)}</div>
                  <div className="sess-sub">
                    {row.model ? (
                      <ModelLabel name={row.model} size={14} />
                    ) : (
                      sourceLabel(row.source)
                    )}
                  </div>
                </div>
                <span className="sess-time">{relativeTime(row.ended_at)}</span>
                <span className="sess-tokens">{formatCompact(displayedTokens(row, basis))}</span>
              </button>
            </li>
          ))}
          {recent.length === 0 ? (
            <li className="empty">
              <EmptyState compact icon="sessions" title={t("暂无会话")} />
            </li>
          ) : null}
        </ul>
      </article>
    </section>
  );
}

function CostCompositionPanel({ data, theme }: { data: OverviewDto; theme: ResolvedTheme }) {
  const { locale } = useI18n();
  const palette = chartPalette(theme);
  const mix = useMemo(() => costComposition(data, palette), [data, palette, locale]);
  if (mix.kind === "empty") {
    return (
      <EmptyState
        icon="cost"
        title={t("当前范围的费用都还没定价")}
        hint={t("配好单价后，这里会按输入、输出、缓存和加速溢价拆开。")}
      />
    );
  }
  const items =
    mix.kind === "native_only"
      ? [{ name: mix.label, value: mix.amount, color: mix.color }]
      : mix.slices.map((slice) => ({ name: slice.label, value: slice.amount, color: slice.color }));
  const total = mix.kind === "native_only" ? mix.amount : mix.total;
  return (
    <>
      <CostDonut theme={theme} total={total} items={items} />
      {mix.kind === "native_only" ? (
        <p className="panel-note">
          {t("来源给的是整笔费用，没有输入、输出和缓存的分项，所以这里不拆成四档。")}
        </p>
      ) : null}
    </>
  );
}

function CostDonut({
  theme,
  total,
  items,
}: {
  theme: ResolvedTheme;
  total: number;
  items: { name: string; value: number; color: string }[];
}) {
  const option = useMemo(() => donutOption(items, theme), [items, theme]);
  return (
    <div className="donut-wrap">
      <DonutChart option={option} centerValue={formatUsdAmount(total)} />
      <div className="legend-col is-dense">
        {items.map((item) => {
          const share = total === 0 ? 0 : (item.value / total) * 100;
          return (
            <LegendRow
              key={item.name}
              color={item.color}
              label={item.name}
              value={formatUsdAmount(item.value)}
              extra={`${share.toFixed(1)}%`}
            />
          );
        })}
      </div>
    </div>
  );
}
