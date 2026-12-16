import { CursorAccountSlot } from "./CursorAccountSlot";
import { DailyBarChart } from "./DailyBarChart";
import { posterSourceLabel } from "./posterFrame";
import type { ReportPosterRenderProps } from "./posterStyleRegistry";
import { ShareBar } from "./ShareBar";
import "./poster.css";
import { t } from "../i18n/index";

/** `dark-analytics` 的渲染件：收编当前周报海报视觉，不是并行的遗留第五套。 */
export function DarkAnalyticsPoster({
  data,
  posterRef,
  posterId = "report-poster",
}: ReportPosterRenderProps) {
  return (
    <article ref={posterRef} id={posterId} className="report-poster">
      <p className="rp-kicker">
        {t(data.kicker)}
        <span className="rp-source">{posterSourceLabel(data.signature)}</span>
      </p>
      <p className="rp-range">{data.rangeLabel}</p>
      <p className="rp-total">{data.totalTokensLabel}</p>
      <p className="rp-unit">{data.totalUnit}</p>
      {data.totalCostLabel ? <p className="rp-cost">{data.totalCostLabel}</p> : null}
      {data.comments.length > 0 ? (
        <div className="rp-comments">
          {data.comments.map((comment) => (
            <p key={comment}>{comment}</p>
          ))}
        </div>
      ) : null}
      {data.days.length > 0 ? (
        <section className="rp-panel">
          <h2 className="rp-panel-title">{data.barsTitle ?? t("按天节奏")}</h2>
          <DailyBarChart days={data.days} ariaLabel={data.barsAriaLabel} />
        </section>
      ) : null}
      {data.sources.length > 0 ? (
        <section className="rp-panel">
          <h2 className="rp-panel-title">{t("来源占比")}</h2>
          <ShareBar sources={data.sources} />
        </section>
      ) : null}
      {data.cursorAccount ? (
        <section className="rp-panel">
          <CursorAccountSlot
            data={data.cursorAccount}
            titleClass="rp-panel-title"
            tokensClass="rp-stat-value"
            noteClass="rp-stat-label"
          />
        </section>
      ) : null}
      {data.stats.length > 0 ? (
        <ul className="rp-stats">
          {data.stats.map((stat) => (
            <li key={t(stat.label)}>
              <span className="rp-stat-label">{t(stat.label)}</span>
              <span className="rp-stat-value">{stat.value}</span>
            </li>
          ))}
        </ul>
      ) : null}
    </article>
  );
}
