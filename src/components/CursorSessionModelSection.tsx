import { useMemo, useState } from "react";
import type { ResolvedTheme } from "../hooks/useTheme";
import { chartClickName } from "../lib/chartClick";
import { OTHER_CHART_COLOR, openDimensionColor } from "../lib/chartColors";
import { MODEL_OTHER_SLICE, donutOption } from "../lib/chartTheme";
import { formatCompact, formatTokens } from "../lib/format";
import { foldLongTail } from "../lib/longTail";
import type { CursorSessionSummaryDto } from "../types";
import { DonutChart } from "./DonutChart";
import { DonutOtherLegend } from "./DonutOtherLegend";
import { LegendRow } from "./Kpi";
import { useI18n, t } from "../i18n/index";

export function CursorSessionModelSection({
  data,
  theme,
}: {
  data: CursorSessionSummaryDto;
  theme: ResolvedTheme;
}) {
  const { locale } = useI18n();
  const [otherOpen, setOtherOpen] = useState(false);
  const modelTotal = data.by_model.reduce((sum, row) => sum + row.session_count, 0);
  const sourceTotal = data.by_source.reduce((sum, row) => sum + row.session_count, 0);

  const foldedModels = useMemo(
    () =>
      foldLongTail(
        data.by_model,
        (row) => (modelTotal > 0 ? row.session_count / modelTotal : 0),
        { maxVisible: 6, minShare: 0.01, minHead: 3, minTailCount: 2 },
      ),
    [data.by_model, modelTotal],
  );
  const otherSessions = foldedModels.tail.reduce((sum, row) => sum + row.session_count, 0);

  const modelOption = useMemo(() => {
    const slices = foldedModels.head.map((row) => ({
      name: row.name,
      value: row.session_count,
      color: openDimensionColor("model", row.name),
    }));
    if (otherSessions > 0) {
      slices.push({
        name: MODEL_OTHER_SLICE,
        value: otherSessions,
        color: OTHER_CHART_COLOR,
      });
    }
    return donutOption(slices, theme);
  }, [foldedModels.head, otherSessions, theme, locale]);

  return (
    <section className="panel partition">
      <div className="panel-head">
        <h2>{t("按模型")}</h2>
      </div>
      {data.by_model.length > 0 ? (
        <div className="donut-wrap">
          <DonutChart
            option={modelOption}
            centerValue={formatCompact(modelTotal)}
            onEvents={
              foldedModels.tail.length > 0
                ? {
                    click: (params) => {
                      if (chartClickName(params) === MODEL_OTHER_SLICE) {
                        setOtherOpen((open) => !open);
                      }
                    },
                  }
                : undefined
            }
          />
          <div className="legend-col">
            {foldedModels.head.map((row) => (
              <LegendRow
                key={row.name}
                color={openDimensionColor("model", row.name)}
                label={row.name}
                value={t("{v0} 会话", { v0: formatTokens(row.session_count) })}
              />
            ))}
            {foldedModels.tail.length > 0 ? (
              <DonutOtherLegend
                color={OTHER_CHART_COLOR}
                count={foldedModels.tail.length}
                open={otherOpen}
                value={t("{v0} 会话", { v0: formatTokens(otherSessions) })}
                expandLabel={t("展开其他 {v0} 个模型", { v0: foldedModels.tail.length })}
                collapseLabel={t("收起其他 {v0} 个模型", { v0: foldedModels.tail.length })}
                onToggle={() => setOtherOpen((open) => !open)}
              >
                {foldedModels.tail.map((row) => (
                  <div className="legend-row-wrap" key={row.name} role="listitem">
                    <LegendRow
                      color={openDimensionColor("model", row.name)}
                      label={row.name}
                      value={t("{v0} 会话", { v0: formatTokens(row.session_count) })}
                    />
                  </div>
                ))}
              </DonutOtherLegend>
            ) : null}
            {data.by_source.length > 0 ? (
              <p className="note">
                {t("来源")}{" "}
                {data.by_source
                  .map((row) => `${row.name} ${formatTokens(row.session_count)}`)
                  .join(" · ")}
                {sourceTotal > 0 ? t("（{v0}）", { v0: formatTokens(sourceTotal) }) : ""}
              </p>
            ) : null}
            {data.by_extension.length > 0 ? (
              <p className="note">
                {t("扩展名")}{" "}
                {data.by_extension
                  .map((row) => `${row.name} ${formatTokens(row.file_count)}`)
                  .join(" · ")}
              </p>
            ) : null}
          </div>
        </div>
      ) : (
        <p className="note">{t("暂无模型 enrich 数据（纯问答或未关联 ai_code_hashes）。")}</p>
      )}
    </section>
  );
}
