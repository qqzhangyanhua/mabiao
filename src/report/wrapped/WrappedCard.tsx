import type { ComponentType, Ref } from "react";
import { SourceGlyph } from "../../components/sourceGlyph";
import { t } from "../../i18n/index";
import type { GalleryAspectRatio } from "../../lib/sharePreference";
import type { WrappedViewModel } from "../../lib/wrappedCopy";
import { isReportMetricCard } from "../../lib/wrappedMetricCopy";
import type { ReportCardId } from "../../types";
import { MABIAO_SITE_URL, WRAPPED_BRAND_LABEL } from "../posterFrame";
import { resolveWrappedSkin, type WrappedSkinId } from "./skinRegistry";
import {
  CircadianCardBody,
  LateNightCardBody,
  RhythmCardBody,
} from "./WrappedTemporalCards";
import {
  DebugStoryCardBody,
  HumanMomentsCardBody,
  ThemesCardBody,
} from "./WrappedSemanticCards";
import { VocabularyCardBody } from "./WrappedVocabularyCard";
import { AnnualReviewCardBody } from "./WrappedAnnualReviewCard";
import {
  AnnualJourneyCardBody,
  AnnualMomentsCardBody,
  PersonaSpectrumPanel,
} from "./WrappedAnnualHighlightsCards";
import { MetricPanels } from "./WrappedMetricCard";

type WrappedCardProps = {
  data: WrappedViewModel;
  cardId: ReportCardId;
  skinId: WrappedSkinId;
  aspect?: GalleryAspectRatio;
  stepIndex: number;
  totalSteps: number;
  interactive?: boolean;
  cardRef?: Ref<HTMLElement | null>;
  cardDomId?: string;
};

const ASPECT_CLASS: Record<GalleryAspectRatio, string> = {
  "9:16": "wrapped-card--9-16",
  "3:4": "wrapped-card--3-4",
  "1:1": "wrapped-card--1-1",
  "16:9": "wrapped-card--16-9",
};

function RhythmMiniBars({ bars, ariaLabel }: { bars: { label: string; tokens: number }[]; ariaLabel: string }) {
  if (bars.length === 0) {
    return null;
  }
  const max = Math.max(...bars.map((bar) => bar.tokens), 1);
  const width = 440;
  const height = 52;
  const gap = bars.length > 20 ? 2 : 5;
  const barWidth = Math.max(2, (width - gap * Math.max(bars.length - 1, 0)) / bars.length);
  return (
    <svg
      className="wc-rhythm-svg"
      viewBox={`0 0 ${width} ${height}`}
      role="img"
      aria-label={ariaLabel}
    >
      {bars.map((bar, index) => {
        const isZero = bar.tokens <= 0;
        const isPeak = !isZero && bar.tokens === max;
        const barHeight = isZero ? 4 : Math.max(6, Math.round((bar.tokens / max) * (height - 4)));
        const x = index * (barWidth + gap);
        const y = height - barHeight;
        const cls = isZero
          ? "wc-bar-rect is-zero"
          : isPeak
            ? "wc-bar-rect is-peak"
            : "wc-bar-rect";
        return (
          <rect
            key={`${bar.label}-${index}`}
            className={cls}
            x={x}
            y={y}
            width={barWidth}
            height={barHeight}
            rx={Math.min(3, barWidth / 2)}
          />
        );
      })}
    </svg>
  );
}

function CoverCardBody({ data }: { data: WrappedViewModel }) {
  const { cover } = data;
  return (
    <div className="wc-body wc-body--cover">
      <div>
        <h1 className="wc-title">{cover.title}</h1>
        <div className="wc-range-row" style={{ marginTop: 12 }}>
          <p className="wc-range">{data.rangeLabel}</p>
          {data.inProgressLabel ? <span className="wc-pill">{data.inProgressLabel}</span> : null}
        </div>
        <p className="wc-subtitle" style={{ marginTop: 10 }}>
          {cover.subtitle}
        </p>
      </div>

      <section className="wc-hero">
        <p className="wc-hero-num">{cover.totalTokensLabel}</p>
        <div className="wc-hero-meta">
          <p className="wc-hero-unit">{cover.totalUnit}</p>
          {cover.totalCostLabel ? <p className="wc-hero-cost">{cover.totalCostLabel}</p> : null}
        </div>
        <p className="wc-hero-analogy">{cover.analogyLabel}</p>
      </section>

      {cover.sources.length > 0 ? (
        <section className="wc-panel">
          <h2 className="wc-panel-title">{t("已活跃来源")}</h2>
          <div className="wc-source-grid">
            {cover.sources.map((source) => (
              <span key={source.slug} className="wc-source-badge">
                <span className="wc-source-glyph" style={{ color: source.color }}>
                  <SourceGlyph source={source.slug} size={14} />
                </span>
                <span>{source.label}</span>
                <span className="wc-source-pct">{source.pctLabel}</span>
              </span>
            ))}
          </div>
        </section>
      ) : null}
    </div>
  );
}

function OverviewCardBody({ data }: { data: WrappedViewModel }) {
  const { overview } = data;
  const maxProjectPct = Math.max(...overview.projects.map((project) => project.sharePct), 1);
  return (
    <div className="wc-body">
      <section className="wc-hero">
        <p className="wc-hero-num">{overview.totalTokensLabel}</p>
        <div className="wc-hero-meta">
          <p className="wc-hero-unit">{overview.totalUnit}</p>
          {overview.totalCostLabel ? (
            <p className="wc-hero-cost">{overview.totalCostLabel}</p>
          ) : null}
        </div>
      </section>

      <div className="wc-kpi-grid">
        {overview.kpis.map((kpi) => (
          <div key={kpi.label} className="wc-kpi">
            <span className="wc-kpi-label">{kpi.label}</span>
            <span className="wc-kpi-value">{kpi.value}</span>
          </div>
        ))}
      </div>

      {overview.sources.length > 0 ? (
        <section className="wc-panel">
          <h2 className="wc-panel-title">{t("来源占比")}</h2>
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
        </section>
      ) : null}

      {overview.models.length > 0 ? (
        <section className="wc-panel">
          <h2 className="wc-panel-title">{t("主力模型")}</h2>
          <ul className="wc-tags">
            {overview.models.map((model) => (
              <li key={model} className="wc-tag">
                {model}
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {overview.projects.length > 0 ? (
        <section className="wc-panel">
          <h2 className="wc-panel-title">{t("高频项目")}</h2>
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
                    style={{ width: `${Math.max(8, Math.round((project.sharePct / maxProjectPct) * 100))}%` }}
                  />
                </div>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {overview.cursorAccount ? (
        <section className="wc-cursor-box">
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
    </div>
  );
}

function PersonaCardBody({ data }: { data: WrappedViewModel }) {
  const { persona } = data;
  return (
    <div className="wc-body">
      <section className="wc-persona-banner">
        <div className="wc-pill-row">
          <span className="wc-pill">{persona.badgeLabel}</span>
          {persona.secondaryBadge ? (
            <span className="wc-pill wc-pill--secondary">{persona.secondaryBadge}</span>
          ) : null}
          <span className="wc-pill wc-pill--subtle">{persona.chronotypeTitle}</span>
        </div>
        <h1 className="wc-persona-title">{persona.title}</h1>
        <p className="wc-persona-desc">{persona.description}</p>
        {persona.loadoutLabel ? (
          <p className="wc-persona-loadout">{persona.loadoutLabel}</p>
        ) : null}
      </section>

      {persona.traits.length > 0 ? (
        <ul className="wc-traits">
          {persona.traits.map((trait) => (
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

      {persona.spectrum.length > 0 ? (
        <PersonaSpectrumPanel spectrum={persona.spectrum} />
      ) : persona.rhythmBars.length > 0 ? (
        <section className="wc-panel">
          <h2 className="wc-panel-title">{persona.rhythmLabel}</h2>
          <RhythmMiniBars bars={persona.rhythmBars} ariaLabel={persona.rhythmLabel} />
        </section>
      ) : null}

      <div className="wc-kpi-grid">
        {persona.kpis.map((kpi) => (
          <div key={kpi.label} className="wc-kpi">
            <span className="wc-kpi-label">{kpi.label}</span>
            <span className="wc-kpi-value">{kpi.value}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

const CARD_BODIES: Partial<
  Record<ReportCardId, ComponentType<{ data: WrappedViewModel; interactive?: boolean }>>
> = {
  cover: CoverCardBody,
  overview: OverviewCardBody,
  rhythm: RhythmCardBody,
  annual_review: AnnualReviewCardBody,
  annual_moments: AnnualMomentsCardBody,
  annual_journey: AnnualJourneyCardBody,
  circadian: CircadianCardBody,
  late_night: LateNightCardBody,
  vocabulary: VocabularyCardBody,
  themes: ThemesCardBody,
  debug_story: DebugStoryCardBody,
  human_moments: HumanMomentsCardBody,
  persona: PersonaCardBody,
};

export function WrappedCard({
  data,
  cardId,
  skinId,
  aspect = "9:16",
  stepIndex,
  totalSteps,
  interactive = false,
  cardRef,
  cardDomId = "wrapped-card",
}: WrappedCardProps) {
  const skin = resolveWrappedSkin(skinId);
  const CardBody = CARD_BODIES[cardId];
  const metric = isReportMetricCard(cardId) ? data.metricCards[cardId] : undefined;
  const footRight =
    cardId === "persona" ? (data.persona.footerTag ?? data.rangeLabel) : data.rangeLabel;

  return (
    <article
      ref={cardRef}
      id={cardDomId}
      className={`wrapped-card ${ASPECT_CLASS[aspect]} ${skin.className}`}
      data-wrapped-card={cardId}
      data-wrapped-skin={skin.id}
      data-wrapped-aspect={aspect}
    >
      <div className="wc-backdrop" aria-hidden="true" />
      <header className="wc-head">
        <div className="wc-head-left">
          <p className="wc-kicker">{data.kicker}</p>
          {data.signature ? (
            <span className="wc-sig-pill" data-poster-signature="true">
              {data.signature}
            </span>
          ) : null}
        </div>
        <div className="wc-head-right">
          <span className="wc-source-pill" data-poster-brand-url="true">
            <svg width="11" height="11" viewBox="0 0 16 16" fill="none" aria-hidden="true">
              <rect x="2" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
              <rect x="9" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
              <rect x="2" y="9" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
              <rect x="9.5" y="9.5" width="4" height="4" rx="1" fill="currentColor" />
            </svg>
            <span>{MABIAO_SITE_URL}</span>
          </span>
          <span className="wc-step">
            {String(stepIndex + 1).padStart(2, "0")} / {String(totalSteps).padStart(2, "0")}
          </span>
        </div>
      </header>

      {CardBody ? <CardBody data={data} interactive={interactive} /> : null}
      {metric ? (
        <div className="wc-body wc-table-card">
          <div className="wc-card-head-block">
            <div className="wc-pill-row">
              <span className="wc-pill">{t("数据维度")}</span>
            </div>
            <h2 className="wc-card-title">{metric.title}</h2>
          </div>
          <MetricPanels card={metric} />
        </div>
      ) : null}

      <footer className="wc-foot">
        <span>{WRAPPED_BRAND_LABEL}</span>
        <span className="wc-foot-right">{footRight}</span>
      </footer>
    </article>
  );
}
