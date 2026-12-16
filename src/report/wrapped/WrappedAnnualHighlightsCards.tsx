import { t } from "../../i18n/index";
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

export function AnnualMomentsPanels({
  moments,
}: {
  moments: WrappedAnnualMomentsViewModel;
}) {
  return (
    <div className="wc-medal-grid">
      {moments.medals.map((medal) => (
        <section
          key={medal.key}
          className={
            medal.accent === "secondary" ? "wc-medal-card is-secondary" : "wc-medal-card"
          }
        >
          <div className="wc-medal-top">
            <span
              className={
                medal.accent === "secondary" ? "wc-pill wc-pill--secondary" : "wc-pill"
              }
            >
              {medal.badge}
            </span>
            <span className="wc-medal-meta">{medal.meta}</span>
          </div>
          <p className="wc-medal-value">{medal.value}</p>
          <p className="wc-medal-desc">{medal.description}</p>
        </section>
      ))}
    </div>
  );
}

export function AnnualMomentsCardBody({ data }: { data: WrappedViewModel }) {
  const { annualMoments } = data;
  if (!annualMoments) return null;
  return (
    <div className="wc-body">
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("年度回顾")}</span>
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
