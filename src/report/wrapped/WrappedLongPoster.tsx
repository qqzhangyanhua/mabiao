import type { ReactNode, Ref } from "react";
import { t } from "../../i18n/index";
import type { WrappedViewModel } from "../../lib/wrappedCopy";
import { REPORT_METRIC_CARDS } from "../../lib/wrappedMetricCopy";
import { MABIAO_SITE_URL, WRAPPED_BRAND_LABEL } from "../posterFrame";
import { resolveWrappedSkin, type WrappedSkinId } from "./skinRegistry";
import { AnnualReviewPanels } from "./WrappedAnnualReviewCard";
import {
  AnnualJourneyPanels,
  AnnualMomentsPanels,
  PersonaSpectrumPanel,
} from "./WrappedAnnualHighlightsCards";
import { MetricPanels } from "./WrappedMetricCard";
import {
  CircadianRadialSvg,
  CircadianWeekdayComparePanel,
  LateNightAttributionPanel,
  RhythmVisualPanels,
} from "./WrappedTemporalCards";
import { SemanticHighlightsLongSection } from "./WrappedSemanticCards";
import { VocabularyLongSection } from "./WrappedVocabularyCard";

/** 浓缩长图预留的对话语义扩展插槽（供后续 Stage 2 高频词/口头禅与高光区块接入）。 */
export type WrappedLongPosterSlots = {
  vocabulary?: ReactNode;
  highlights?: ReactNode;
};

type WrappedLongPosterProps = {
  data: WrappedViewModel;
  skinId: WrappedSkinId;
  posterRef?: Ref<HTMLElement | null>;
  slots?: WrappedLongPosterSlots;
};

export function WrappedLongPoster({
  data,
  skinId,
  posterRef,
  slots,
}: WrappedLongPosterProps) {
  const skin = resolveWrappedSkin(skinId);
  const {
    cover,
    overview,
    persona,
    rhythm,
    annualReview,
    annualMoments,
    annualJourney,
    circadian,
    lateNight,
  } = data;
  const enabled = new Set(data.enabledCards);
  const showPersona = enabled.has("persona");
  const showOverview = enabled.has("overview");
  const showRhythm = Boolean(rhythm) && enabled.has("rhythm");
  const showAnnualReview = Boolean(annualReview) && enabled.has("annual_review");
  const showAnnualMoments = Boolean(annualMoments) && enabled.has("annual_moments");
  const showAnnualJourney = Boolean(annualJourney) && enabled.has("annual_journey");
  const showCircadian = Boolean(circadian) && enabled.has("circadian");
  const showLateNight = Boolean(lateNight) && enabled.has("late_night");
  const showVocabulary = Boolean(data.vocabulary) && enabled.has("vocabulary");
  const visibleThemes = enabled.has("themes") ? data.themes : null;
  const visibleDebugStory = enabled.has("debug_story") ? data.debugStory : null;
  const visibleHumanMoments = enabled.has("human_moments") ? data.humanMoments : null;
  const maxProjectPct = Math.max(...overview.projects.map((project) => project.sharePct), 1);
  const footRight = showPersona ? (persona.footerTag ?? data.rangeLabel) : data.rangeLabel;

  return (
    <article
      ref={posterRef}
      id="wrapped-long-poster"
      className={`wrapped-long-poster ${skin.className}`}
      data-wrapped-long-poster="true"
      data-wrapped-skin={skin.id}
    >
      <div className="wc-backdrop" aria-hidden="true" />

      <div className="wlp-content">
        {/* 1. 周期封面与进行中标注 */}
        <header className="wlp-section wlp-cover" data-long-section="cover">
          <div className="wc-head">
            <div className="wc-head-left">
              <p className="wc-kicker">{data.kicker}</p>
              {data.signature ? (
                <span className="wc-sig-pill" data-poster-signature="true">
                  {data.signature}
                </span>
              ) : null}
            </div>
            <span className="wc-source-pill" data-poster-brand-url="true">
              <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                <rect x="2" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
                <rect x="9" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
                <rect x="2" y="9" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
                <rect x="9.5" y="9.5" width="4" height="4" rx="1" fill="currentColor" />
              </svg>
              <span>{MABIAO_SITE_URL}</span>
            </span>
          </div>
          <h1 className="wlp-title">{cover.title}</h1>
          <div className="wc-range-row">
            <p className="wc-range">{data.rangeLabel}</p>
            {data.inProgressLabel ? <span className="wc-pill">{data.inProgressLabel}</span> : null}
          </div>
          <p className="wc-subtitle">{cover.subtitle}</p>

          <div className="wc-hero wlp-hero">
            <p className="wc-hero-num">{overview.totalTokensLabel}</p>
            <div className="wc-hero-meta">
              <p className="wc-hero-unit">{overview.totalUnit}</p>
              {overview.totalCostLabel ? (
                <p className="wc-hero-cost">{overview.totalCostLabel}</p>
              ) : null}
            </div>
            <p className="wc-hero-analogy">{cover.analogyLabel}</p>
          </div>
        </header>

        {/* 2. 编程人格、双标签、五维风格光谱与实证特质 */}
        {showPersona ? (
          <section className="wlp-section" data-long-section="persona">
            <div className="wc-persona-banner">
              <div className="wc-pill-row">
                <span className="wc-pill">{persona.badgeLabel}</span>
                {persona.secondaryBadge ? (
                  <span className="wc-pill wc-pill--secondary">{persona.secondaryBadge}</span>
                ) : null}
                <span className="wc-pill wc-pill--subtle">{persona.chronotypeTitle}</span>
              </div>
              <h2 className="wc-persona-title">{persona.title}</h2>
              <p className="wc-persona-desc">{persona.description}</p>
              {persona.loadoutLabel ? (
                <p className="wc-persona-loadout">{persona.loadoutLabel}</p>
              ) : null}
            </div>
            {persona.spectrum.length > 0 ? (
              <PersonaSpectrumPanel spectrum={persona.spectrum} />
            ) : null}
            {persona.traits.length > 0 ? (
              <ul className="wc-traits">
                {persona.traits.slice(0, 3).map((trait) => (
                  <li key={trait} className="wc-trait">
                    <span className="wc-trait-mark" aria-hidden="true" />
                    <span>{trait}</span>
                  </li>
                ))}
              </ul>
            ) : null}
            {persona.closingQuote ? (
              <blockquote className="wc-closing-quote" data-narrative-closing-quote="true">
                “{persona.closingQuote}”
              </blockquote>
            ) : null}
          </section>
        ) : null}

        {/* 3. 核心 KPI、来源占比、主力模型与高频项目 */}
        {showOverview ? (
          <section className="wlp-section" data-long-section="kpis">
            <h2 className="wc-panel-title">{t("核心指标")}</h2>
            <div className="wlp-kpi-grid">
              {overview.longKpis.map((kpi) => (
                <div key={kpi.label} className="wc-kpi wc-kpi--compact">
                  <span className="wc-kpi-label">{kpi.label}</span>
                  <span className="wc-kpi-value">{kpi.value}</span>
                </div>
              ))}
            </div>

            {overview.sources.length > 0 ? (
              <div className="wc-panel">
                <h3 className="wc-panel-title">{t("来源占比")}</h3>
                <div className="wc-share-bar">
                  {overview.sources
                    .filter((source) => source.pct > 0)
                    .map((source) => (
                      <span
                        key={source.slug}
                        className="wc-share-seg"
                        style={{ width: `${source.pct}%`, background: source.color }}
                      />
                    ))}
                </div>
                <ul className="wc-share-legend">
                  {overview.sources.map((source) => (
                    <li key={source.slug}>
                      <span className="wc-dot" style={{ background: source.color }} />
                      <span>
                        {source.label} {source.pctLabel}
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}

            {overview.models.length > 0 || overview.projects.length > 0 ? (
              <div
                className={
                  overview.models.length > 0 && overview.projects.length > 0
                    ? "wlp-two-col"
                    : "wlp-stack"
                }
              >
                {overview.models.length > 0 ? (
                  <div className="wc-panel">
                    <h3 className="wc-panel-title">{t("主力模型")}</h3>
                    <ul className="wc-tags">
                      {overview.models.map((model) => (
                        <li key={model} className="wc-tag">
                          {model}
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}

                {overview.projects.length > 0 ? (
                  <div className="wc-panel">
                    <h3 className="wc-panel-title">{t("高频项目")}</h3>
                    <ul className="wc-projects">
                      {overview.projects.map((project) => (
                        <li key={project.key} className="wc-project-row">
                          <div className="wc-project-meta">
                            <span className="wc-project-name">{project.label}</span>
                            <span className="wc-project-val">
                              {project.tokensLabel} · {project.sharePct}%
                            </span>
                          </div>
                          <div className="wc-project-track">
                            <div
                              className="wc-project-fill"
                              style={{
                                width: `${Math.max(8, Math.round((project.sharePct / maxProjectPct) * 100))}%`,
                              }}
                            />
                          </div>
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}
              </div>
            ) : null}
          </section>
        ) : null}

        {/* 4. 热力图 / 周期节奏 */}
        {showRhythm && rhythm ? (
          <section
            className="wlp-section"
            data-long-section="rhythm"
            data-rhythm-layout={rhythm.layout}
          >
            <div className="wlp-section-head">
              <h2 className="wlp-section-title">{rhythm.title}</h2>
              <p className="wc-subtitle">{rhythm.subtitle}</p>
            </div>
            <div className="wc-kpi-grid wc-kpi-grid--3">
              {rhythm.kpis.map((kpi, index) => (
                <div key={kpi.label} className="wc-kpi wc-kpi--compact">
                  <span className="wc-kpi-label">{kpi.label}</span>
                  <span className="wc-kpi-value">{kpi.value}</span>
                  {index === 1 && rhythm.streakNote ? (
                    <span className="wc-cursor-note">{rhythm.streakNote}</span>
                  ) : null}
                </div>
              ))}
            </div>
            <RhythmVisualPanels rhythm={rhythm} />
          </section>
        ) : null}

        {showAnnualReview && annualReview ? (
          <section className="wlp-section" data-long-section="annual_review">
            <div className="wlp-section-head">
              <div className="wc-pill-row">
                <span className="wc-pill">{t("年度回顾")}</span>
              </div>
              <h2 className="wlp-section-title">{annualReview.title}</h2>
            </div>
            <AnnualReviewPanels review={annualReview} />
          </section>
        ) : null}

        {showAnnualMoments && annualMoments ? (
          <section className="wlp-section" data-long-section="annual_moments">
            <div className="wlp-section-head">
              <div className="wc-pill-row">
                <span className="wc-pill">{t("年度回顾")}</span>
                <span className="wc-pill wc-pill--secondary">
                  {t("已解锁 {count} 枚", { count: annualMoments.medals.length })}
                </span>
              </div>
              <h2 className="wlp-section-title">{annualMoments.title}</h2>
              <p className="wc-subtitle">{annualMoments.subtitle}</p>
            </div>
            <AnnualMomentsPanels moments={annualMoments} />
          </section>
        ) : null}

        {showAnnualJourney && annualJourney ? (
          <section className="wlp-section" data-long-section="annual_journey">
            <div className="wlp-section-head">
              <div className="wc-pill-row">
                <span className="wc-pill">{t("年度回顾")}</span>
                <span className="wc-pill wc-pill--secondary">
                  {annualJourney.partnerStyleBadge}
                </span>
              </div>
              <h2 className="wlp-section-title">{annualJourney.title}</h2>
              <p className="wc-subtitle">{annualJourney.subtitle}</p>
            </div>
            <AnnualJourneyPanels journey={annualJourney} />
          </section>
        ) : null}

        {/* 5. 24 小时生物钟 */}
        {showCircadian && circadian ? (
          <section
            className="wlp-section"
            data-long-section="circadian"
            data-chronotype={circadian.chronotypeId}
          >
            <div className="wlp-section-head">
              <div className="wc-pill-row">
                <span className="wc-pill">{t("24 小时生物钟")}</span>
                <span className="wc-pill wc-pill--subtle">{circadian.chronotypeTitle}</span>
              </div>
              <p className="wc-subtitle">{circadian.chronotypeDescription}</p>
            </div>

            <div className="wlp-circ-grid">
              <div className="wc-panel wlp-circ-chart">
                <CircadianRadialSvg circadian={circadian} compact />
              </div>
              <div className="wlp-circ-side">
                <div className="wc-kpi-grid">
                  <div className="wc-kpi wc-kpi--compact">
                    <span className="wc-kpi-label">{t("峰值 4 小时")}</span>
                    <span className="wc-kpi-value">{circadian.peakWindowLabel}</span>
                    <span className="wc-cursor-note">{circadian.peakShareLabel}</span>
                  </div>
                  <div className="wc-kpi wc-kpi--compact">
                    <span className="wc-kpi-label">{t("最安静 3 小时")}</span>
                    <span className="wc-kpi-value">{circadian.quietWindowLabel}</span>
                  </div>
                </div>
                <CircadianWeekdayComparePanel circadian={circadian} />
              </div>
            </div>
          </section>
        ) : null}

        {/* 6. 黄金 / 破晓 / 不眠时刻（若有） */}
        {showLateNight && lateNight ? (
          <section
            className="wlp-section"
            data-long-section="late_night"
            data-late-night-kind={lateNight.kind}
          >
            <div className="wc-pill-row">
              <span className="wc-pill">{lateNight.cardPill}</span>
              <span className="wc-pill wc-pill--subtle">{lateNight.kindBadge}</span>
            </div>

            <div className="wlp-late-grid">
              <div className="wc-clock-hero wlp-clock-hero">
                <p className="wc-clock-eyebrow">{lateNight.dateContextLabel}</p>
                <p className="wc-clock-digits wlp-clock-digits">{lateNight.latestTime}</p>
                <p className="wc-clock-story">{lateNight.storyHeadline}</p>
              </div>
              <div className="wlp-late-side">
                <div className="wc-kpi-grid wc-kpi-grid--3">
                  {lateNight.kpis.map((kpi) => (
                    <div key={kpi.label} className="wc-kpi wc-kpi--compact">
                      <span className="wc-kpi-label">{kpi.label}</span>
                      <span className="wc-kpi-value">{kpi.value}</span>
                    </div>
                  ))}
                </div>
                <LateNightAttributionPanel lateNight={lateNight} />
              </div>
            </div>

            <p className="wlp-late-note">{lateNight.cutoffAnnotation}</p>
          </section>
        ) : null}

        {REPORT_METRIC_CARDS.map((id) => {
          const card = enabled.has(id) ? data.metricCards[id] : undefined;
          return card ? (
            <section key={id} className="wlp-section" data-long-section={id}>
              <div className="wlp-section-head">
                <div className="wc-pill-row">
                  <span className="wc-pill">{t("数据维度")}</span>
                </div>
                <h2 className="wlp-section-title">{card.title}</h2>
              </div>
              <MetricPanels card={card} />
            </section>
          ) : null;
        })}

        {/* 7. 对话语义高频词/口头禅与预留高光区块插槽 */}
        {slots?.vocabulary ? (
          <section className="wlp-section wlp-slot" data-long-slot="vocabulary">
            {slots.vocabulary}
          </section>
        ) : showVocabulary && data.vocabulary ? (
          <section className="wlp-section wlp-slot" data-long-slot="vocabulary">
            <VocabularyLongSection vocabulary={data.vocabulary} />
          </section>
        ) : null}
        {slots?.highlights ? (
          <section className="wlp-section wlp-slot" data-long-slot="highlights">
            {slots.highlights}
          </section>
        ) : visibleThemes || visibleDebugStory || visibleHumanMoments ? (
          <section className="wlp-section wlp-slot" data-long-slot="highlights">
            <SemanticHighlightsLongSection
              themes={visibleThemes}
              debugStory={visibleDebugStory}
              humanMoments={visibleHumanMoments}
            />
          </section>
        ) : null}

        {/* 8. 独立 Cursor 账号用量分区（若有，不计入消耗总量） */}
        {showOverview && overview.cursorAccount ? (
          <section className="wc-cursor-box" data-long-section="cursor_account">
            <h2 className="wc-panel-title">{t("Cursor 账号用量")}</h2>
            <p className="wc-cursor-val">
              {overview.cursorAccount.tokensLabel}
              {overview.cursorAccount.costLabel ? ` · ${overview.cursorAccount.costLabel}` : ""}
            </p>
            {overview.cursorAccount.modelsLabel ? (
              <p className="wc-cursor-note">{overview.cursorAccount.modelsLabel}</p>
            ) : null}
            <p className="wc-cursor-note">{overview.cursorAccount.note}</p>
          </section>
        ) : null}

        <footer className="wc-foot">
          <span>{WRAPPED_BRAND_LABEL}</span>
          <span className="wc-foot-right">{footRight}</span>
        </footer>
      </div>
    </article>
  );
}
