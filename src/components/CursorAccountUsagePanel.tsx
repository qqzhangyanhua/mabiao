import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import { CURSOR_ACCOUNT_AUTO_REFRESH_MINUTES } from "../hooks/usage/constants";
import type { ResolvedTheme } from "../hooks/useTheme";
import { chartClickName } from "../lib/chartClick";
import { openDimensionColor } from "../lib/chartColors";
import {
  MODEL_OTHER_SLICE,
  areaTrendOption,
  donutOption,
  modelSlicesWithTail,
} from "../lib/chartTheme";
import { formatClock, formatCompact, formatTokens, humanStatus } from "../lib/format";
import { cursorAccountDailyTable, cursorAccountModelTable } from "../lib/exportRows";
import type { CursorAccountUsageDto } from "../types";
import { CursorAccountEventTable } from "./CursorAccountEventTable";
import { DonutChart } from "./DonutChart";
import { DonutOtherLegend } from "./DonutOtherLegend";
import { EmptyState } from "./EmptyState";
import { ExportButton } from "./ExportButton";
import { ExportableChart } from "./ExportableChart";
import { KpiCard, LegendRow } from "./Kpi";
import { Button } from "./ui/Button";
import { useI18n, t } from "../i18n/index";

function emptyUsage(): CursorAccountUsageDto {
  return {
    as_of: null,
    event_count: 0,
    input_tokens: 0,
    output_tokens: 0,
    cache_read_tokens: 0,
    cache_creation_tokens: 0,
    total_tokens: 0,
    daily: [],
    by_model: [],
    headless_tokens: 0,
    interactive_tokens: 0,
    headless_share: null,
  };
}

export function CursorAccountUsagePanel({
  theme,
  autoRefresh,
  revision,
  autoRefreshError = null,
  onRefresh,
}: {
  theme: ResolvedTheme;
  autoRefresh: boolean;
  revision: number;
  autoRefreshError?: string | null;
  onRefresh: () => Promise<void>;
}) { const { locale } = useI18n();
  const [usage, setUsage] = useState<CursorAccountUsageDto | null>(null);
  const [hasToken, setHasToken] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    Promise.all([
      invoke<CursorAccountUsageDto>("get_cursor_account_usage"),
      invoke<boolean>("has_cursor_session_token"),
    ])
      .then(([next, configured]) => {
        if (!alive) {
          return;
        }
        setUsage(next);
        setHasToken(configured);
      })
      .catch((err: unknown) => {
        if (alive) {
          setError(humanStatus(err));
        }
      });
    return () => {
      alive = false;
    };
  }, [revision]);

  async function handleRefresh() {
    setBusy(true);
    setError(null);
    try {
      await onRefresh();
      setHasToken(true);
    } catch (err: unknown) {
      setError(humanStatus(err));
    } finally {
      setBusy(false);
    }
  }

  const panelError = error ?? autoRefreshError;
  const data = usage ?? emptyUsage();
  const asOf = formatClock(data.as_of);
  const showEmpty = data.event_count === 0 && data.total_tokens === 0;
  const [otherModelsOpen, setOtherModelsOpen] = useState(false);
  const { slices: cursorModelSlices, tail: cursorOtherModels } = useMemo(
    () => modelSlicesWithTail(data.by_model),
    [data.by_model],
  );
  const trendOption = useMemo(() => areaTrendOption(data.daily, theme), [data.daily, theme, locale]);
  const modelOption = useMemo(
    () => donutOption(cursorModelSlices, theme),
    [cursorModelSlices, theme, locale],
  );
  const headlessOption = useMemo(
    () =>
      donutOption(
        [
          { name: t("后台"), value: data.headless_tokens, color: "#8b6cff" },
          { name: t("交互"), value: data.interactive_tokens, color: "#22d3ee" },
        ],
        theme,
      ),
    [data.headless_tokens, data.interactive_tokens, theme, locale],
  );
  const headlessPct =
    data.headless_share == null ? "—" : `${(data.headless_share * 100).toFixed(1)}%`;

  return (
    <div className="stack">
      <section className="panel partition">
        <div className="panel-head">
          <div>
            <h2>{t("Cursor 账号用量")}</h2>
            <p className="note">
              {t("云端账号 / 含全部设备 / 全时段 / 仅 token 无费用 /")}{" "}
              {autoRefresh
                ? t("每 {v0} 分钟自动刷新", { v0: CURSOR_ACCOUNT_AUTO_REFRESH_MINUTES })
                : t("需手动刷新")}{" "}
              {t("· 最后刷新于")} {asOf} {t("/ 已缓存")} {formatTokens(data.event_count)} {t("条")}</p>
          </div>
          <Button variant="accent" disabled={busy} onClick={() => void handleRefresh()}>
            {busy ? t("刷新中…") : t("刷新")}
          </Button>
        </div>
        {panelError ? (
          <p className="panel-note snapshot-error" role="alert">
            {panelError}
          </p>
        ) : null}
      </section>

      {showEmpty ? (
        <div className="panel partition">
          {hasToken ? (
            <EmptyState
              icon="cursor"
              title={t("尚未拉取 Cursor 账号用量")}
              hint={t("已读到本机 Cursor 登录态。点刷新从云端拉取，或在设置里打开独立自动刷新；离线时会继续展示上次成功结果。该数据是账号级用量，不会并入本机 token 总量。")}
            />
          ) : (
            <EmptyState
              icon="cursor"
              title={t("未找到 Cursor 登录态")}
              hint={t("请确认本机装了 Cursor 客户端并已登录，登录态会被自动读取，无需手动配置。该数据是账号级用量，不会并入本机 token 总量。")}
            />
          )}
        </div>
      ) : (
        <>
          <section className="kpi-row cursor-kpis-4">
            <KpiCard
              icon="trend"
              tone="purple"
              label={t("总量")}
              value={formatTokens(data.total_tokens)}
            />
            <KpiCard
              icon="sessions"
              tone="cyan"
              label={t("输入")}
              value={formatTokens(data.input_tokens)}
            />
            <KpiCard
              icon="model"
              tone="orange"
              label={t("输出")}
              value={formatTokens(data.output_tokens)}
            />
            <KpiCard
              icon="daily"
              tone="blue"
              label={t("缓存读 / 写")}
              value={`${formatTokens(data.cache_read_tokens)} / ${formatTokens(data.cache_creation_tokens)}`}
            />
          </section>
          <section className="panel partition">
            <div className="panel-head">
              <h2>{t("按天趋势")}</h2>
              <ExportButton
                filename={t("Cursor账号按天")}
                headers={cursorAccountDailyTable(data).headers}
                rows={cursorAccountDailyTable(data).rows}
              />
            </div>
            <ExportableChart
              option={trendOption}
              filename="cursor-account-daily"
              style={{ height: 280 }}
            />
          </section>
          <div className="split-2">
            <section className="panel partition">
              <div className="panel-head">
                <h2>{t("按模型")}</h2>
                <ExportButton
                  filename={t("Cursor账号按模型")}
                  headers={cursorAccountModelTable(data).headers}
                  rows={cursorAccountModelTable(data).rows}
                />
              </div>
              <div className="donut-wrap">
                <DonutChart
                  option={modelOption}
                  centerValue={formatCompact(data.total_tokens)}
                  onEvents={
                    cursorOtherModels.length > 0
                      ? {
                          click: (params) => {
                            if (chartClickName(params) === MODEL_OTHER_SLICE) {
                              setOtherModelsOpen((open) => !open);
                            }
                          },
                        }
                      : undefined
                  }
                />
                <div className="legend-col">
                  {cursorModelSlices.map((item) =>
                    item.isOther ? (
                      <DonutOtherLegend
                        key={item.name}
                        color={item.color}
                        count={cursorOtherModels.length}
                        open={otherModelsOpen}
                        value={formatTokens(item.value)}
                        extra={
                          data.total_tokens > 0
                            ? `${((item.value / data.total_tokens) * 100).toFixed(1)}%`
                            : undefined
                        }
                        expandLabel={t("展开其他 {v0} 个模型", { v0: cursorOtherModels.length })}
                        collapseLabel={t("收起其他 {v0} 个模型", { v0: cursorOtherModels.length })}
                        onToggle={() => setOtherModelsOpen((open) => !open)}
                      >
                        {cursorOtherModels.map((row) => (
                          <div className="legend-row-wrap" key={row.name} role="listitem">
                            <LegendRow
                              color={openDimensionColor("model", row.name)}
                              label={row.name}
                              value={formatTokens(row.total_tokens)}
                              extra={
                                data.total_tokens > 0
                                  ? `${((row.total_tokens / data.total_tokens) * 100).toFixed(1)}%`
                                  : undefined
                              }
                            />
                          </div>
                        ))}
                      </DonutOtherLegend>
                    ) : (
                      <LegendRow
                        key={item.name}
                        color={item.color}
                        label={item.name}
                        value={formatTokens(item.value)}
                        extra={
                          data.total_tokens > 0
                            ? `${((item.value / data.total_tokens) * 100).toFixed(1)}%`
                            : undefined
                        }
                      />
                    ),
                  )}
                </div>
              </div>
            </section>
            <section className="panel partition">
              <div className="panel-head">
                <h2>{t("后台 / 交互")}</h2>
              </div>
              <div className="donut-wrap">
                <DonutChart option={headlessOption} centerValue={headlessPct} />
                <div className="legend-col">
                  <LegendRow
                    color="#8b6cff"
                    label={t("后台")}
                    value={formatTokens(data.headless_tokens)}
                    extra={headlessPct}
                  />
                  <LegendRow
                    color="#22d3ee"
                    label={t("交互")}
                    value={formatTokens(data.interactive_tokens)}
                    extra={
                      data.total_tokens > 0
                        ? `${((data.interactive_tokens / data.total_tokens) * 100).toFixed(1)}%`
                        : undefined
                    }
                  />
                </div>
              </div>
            </section>
          </div>
          <CursorAccountEventTable
            revision={`${revision}:${data.as_of ?? data.event_count}`}
            eventCount={data.event_count}
            onError={(err) => setError(humanStatus(err))}
          />
        </>
      )}
    </div>
  );
}
