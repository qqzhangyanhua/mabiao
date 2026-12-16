import { t } from "../../i18n/index";
import type { WrappedAnnualReviewViewModel } from "../../lib/wrappedAnnualCopy";
import type { WrappedViewModel } from "../../lib/wrappedCopy";
import { ReportTable } from "./WrappedMetricCard";

export function AnnualReviewPanels({ review }: { review: WrappedAnnualReviewViewModel }) {
  return (
    <>
      {review.summary.length > 0 ? (
        <div className="wc-annual-summary-strip">
          {review.summary.map((text) => (
            <p className="wc-annual-summary-line wc-metric-note" key={text}>
              {text}
            </p>
          ))}
        </div>
      ) : null}
      <section className="wc-panel">
        {review.comparison ? (
          <>
            <h3 className="wc-panel-title">{review.comparison.title}</h3>
            <ReportTable table={review.comparison} />
          </>
        ) : null}
        <p className={review.comparison ? "wc-panel-foot-note" : "wc-cursor-note"}>
          {review.comparisonNote}
        </p>
      </section>
    </>
  );
}

export function AnnualReviewCardBody({ data }: { data: WrappedViewModel }) {
  const { annualReview } = data;
  if (!annualReview) return null;
  return (
    <div className="wc-body wc-table-card">
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("年度回顾")}</span>
        </div>
        <h2 className="wc-card-title">{annualReview.title}</h2>
      </div>
      <AnnualReviewPanels review={annualReview} />
    </div>
  );
}
