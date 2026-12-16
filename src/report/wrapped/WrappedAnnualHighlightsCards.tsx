import { t } from "../../i18n/index";
import type { WrappedAnnualMedalKind } from "../../lib/wrappedAnnualCards";
import type {
  WrappedAnnualJourneyViewModel,
  WrappedAnnualMomentsViewModel,
  WrappedPersonaSpectrumItem,
  WrappedViewModel,
} from "../../lib/wrappedCopy";

export function PersonaSpectrumPanel({
  spectrum,
}: {
  spectrum: WrappedPersonaSpectrumItem[];
}) {
  if (spectrum.length === 0) return null;
  return (
    <section className="wc-panel" data-persona-spectrum="true">
      <h2 className="wc-panel-title">{t("五维开发风格光谱")}</h2>
      <div className="wc-spectrum-list">
        {spectrum.map((item) => (
          <div key={item.key} className="wc-spectrum-row">
            <div className="wc-spectrum-meta">
              <span className="wc-spectrum-label">{item.label}</span>
              <span className="wc-spectrum-score">{item.score}</span>
            </div>
            <div className="wc-spectrum-track">
              <div
                className="wc-spectrum-fill"
                style={{ width: `${Math.max(6, Math.min(100, item.score))}%` }}
              />
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}

function MedalEmblemGlyph({ kind }: { kind: WrappedAnnualMedalKind }) {
  switch (kind) {
    case "milestone":
      return (
        <path
          d="M12 3.8l2.2 4.7 5.1.7-3.7 3.6.9 5.1-4.5-2.4-4.5 2.4.9-5.1-3.7-3.6 5.1-.7L12 3.8Z"
          fill="currentColor"
          fillOpacity="0.22"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinejoin="round"
        />
      );
    case "sessions":
      return (
        <path
          d="M13.2 3.5L6.5 13h4.7l-.8 7.5 7.1-9.8h-4.7l.4-7.2Z"
          fill="currentColor"
          fillOpacity="0.22"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinejoin="round"
        />
      );
    case "streak":
      return (
        <path
          d="M12.6 3.5c.6 2.8-1.4 4.4-2.4 5.9-.9 1.3-1.3 2.5-.8 3.7.7-1.4 1.9-2 2.7-2.2.2 1.8 1.5 2.9 1.5 4.8 0 1.7-1.3 3.1-3 3.1-1.9 0-3.2-1.5-3.2-3.5 0-.6.1-1.1.3-1.6-1.7 1.2-2.7 2.8-2.7 4.7 0 1.4 2.9 2.6 6.8 2.6 4.1 0 6.7-2.7 6.7-6.6 0-4.4-3-8.4-5.9-10.9Z"
          fill="currentColor"
          fillOpacity="0.24"
          stroke="currentColor"
          strokeWidth="1.45"
          strokeLinejoin="round"
        />
      );
    case "marathon":
      return (
        <>
          <path
            d="M7.5 4.8h9v4.6a4.5 4.5 0 0 1-9 0V4.8Z"
            fill="currentColor"
            fillOpacity="0.22"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinejoin="round"
          />
          <path
            d="M7.5 6.4H5.2a1.7 1.7 0 0 0 0 3.4h2.3M16.5 6.4h2.3a1.7 1.7 0 0 1 0 3.4h-2.3M12 13.9v3.8M8.8 19.2h6.4"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </>
      );
    case "peak":
      return (
        <>
          <path
            d="M3.8 18.2l5.3-8.6 3.2 4.6 2.8-3.8 5.1 7.8H3.8Z"
            fill="currentColor"
            fillOpacity="0.22"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinejoin="round"
          />
          <path
            d="M14.8 4.4l.7 1.6 1.6.7-1.6.7-.7 1.6-.7-1.6-1.6-.7 1.6-.7.7-1.6Z"
            fill="currentColor"
          />
        </>
      );
  }
}

export function AnnualMomentsPanels({
  moments,
}: {
  moments: WrappedAnnualMomentsViewModel;
}) {
  return (
    <div
      className={
        moments.medals.length === 1 ? "wc-medal-grid is-single" : "wc-medal-grid"
      }
      data-medal-count={moments.medals.length}
    >
      {moments.medals.map((medal, index) => (
        <section
          key={medal.key}
          data-medal-kind={medal.kind}
          className={
            medal.accent === "secondary" ? "wc-medal-card is-secondary" : "wc-medal-card"
          }
        >
          <div className="wc-medal-head">
            <span className="wc-medal-emblem" aria-hidden="true">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none">
                <MedalEmblemGlyph kind={medal.kind} />
              </svg>
            </span>
            <div className="wc-medal-head-text">
              <span
                className={
                  medal.accent === "secondary" ? "wc-pill wc-pill--secondary" : "wc-pill"
                }
              >
                {medal.badge}
              </span>
            </div>
            <span className="wc-medal-index" aria-hidden="true">
              {String(index + 1).padStart(2, "0")}
            </span>
          </div>

          <p className="wc-medal-value">{medal.value}</p>
          <p className="wc-medal-desc">{medal.description}</p>

          <div className="wc-medal-foot">
            <span className="wc-medal-meta-dot" aria-hidden="true" />
            <span className="wc-medal-meta">{medal.meta}</span>
          </div>
        </section>
      ))}
    </div>
  );
}

export function AnnualMomentsCardBody({ data }: { data: WrappedViewModel }) {
  const { annualMoments } = data;
  if (!annualMoments) return null;
  return (
    <div className="wc-body wc-body--moments">
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("年度回顾")}</span>
          <span className="wc-pill wc-pill--secondary">
            {t("已解锁 {count} 枚", { count: annualMoments.medals.length })}
          </span>
        </div>
        <h2 className="wc-card-title">{annualMoments.title}</h2>
        <p className="wc-subtitle">{annualMoments.subtitle}</p>
      </div>
      <AnnualMomentsPanels moments={annualMoments} />
    </div>
  );
}

export function AnnualJourneyPanels({
  journey,
}: {
  journey: WrappedAnnualJourneyViewModel;
}) {
  return (
    <div className="wc-panel">
      <div
        className={
          journey.partners.length === 1 ? "wc-partner-grid is-single" : "wc-partner-grid"
        }
      >
        {journey.partners.map((partner) => (
          <div
            key={partner.key}
            className={
              partner.accent === "secondary"
                ? "wc-partner-card is-secondary"
                : "wc-partner-card"
            }
          >
            <div className="wc-pill-row">
              <span
                className={
                  partner.accent === "secondary"
                    ? "wc-pill wc-pill--secondary"
                    : "wc-pill"
                }
              >
                {partner.roleBadge}
              </span>
            </div>
            <p className="wc-partner-model">{partner.modelName}</p>
            <p className="wc-partner-stat">{partner.headlineStat}</p>
            <p className="wc-partner-note">{partner.note}</p>
          </div>
        ))}
      </div>
      {journey.monthlyModelsNote ? (
        <p className="wc-monthly-strip-note">
          {journey.monthlyModelsNote}
          {journey.monthlyTieNote ? `   ${journey.monthlyTieNote}` : ""}
        </p>
      ) : null}
    </div>
  );
}

export function AnnualJourneyCardBody({ data }: { data: WrappedViewModel }) {
  const { annualJourney } = data;
  if (!annualJourney) return null;
  return (
    <div className="wc-body">
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("年度回顾")}</span>
          <span className="wc-pill wc-pill--secondary">{annualJourney.partnerStyleBadge}</span>
        </div>
        <h2 className="wc-card-title">{annualJourney.title}</h2>
        <p className="wc-subtitle">{annualJourney.subtitle}</p>
      </div>
      <AnnualJourneyPanels journey={annualJourney} />
    </div>
  );
}
