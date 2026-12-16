import { useState } from "react";
import { t } from "../../i18n/index";
import {
  selectCardHumanMoments,
  type WrappedDebugActItem,
  type WrappedDebugStoryViewModel,
  type WrappedHumanMomentCardItem,
  type WrappedHumanMomentsViewModel,
  type WrappedThemesViewModel,
  type WrappedViewModel,
} from "../../lib/wrappedCopy";

function ThemesListPanel({
  themes,
  compact = false,
}: {
  themes: WrappedThemesViewModel;
  compact?: boolean;
}) {
  const maxShare = Math.max(...themes.themes.map((item) => item.sharePct), 1);
  return (
    <section className="wc-panel" data-themes-list={compact ? undefined : "true"}>
      <ul className="wc-theme-list">
        {themes.themes.map((cluster, index) => (
          <li
            key={cluster.id}
            className="wc-theme-row"
            data-theme-domain={compact ? undefined : cluster.domain}
          >
            <div className="wc-theme-head">
              <span className="wc-theme-name-wrap">
                <span className="wc-dot" style={{ background: cluster.color }} />
                <span className="wc-theme-name">{cluster.title}</span>
              </span>
              <span className="wc-theme-meta">
                {cluster.sharePct}% · {cluster.sessionLabel}
                {cluster.peakLabel ? ` · ${cluster.peakLabel}` : ""}
              </span>
            </div>
            {!compact ? (
              <div className="wc-project-track">
                <div
                  className="wc-project-fill"
                  style={{
                    width: `${Math.max(10, Math.round((cluster.sharePct / maxShare) * 100))}%`,
                    background: cluster.color,
                  }}
                />
              </div>
            ) : null}
            {!compact && index === 0 ? (
              <p className="wc-theme-summary">{cluster.summary}</p>
            ) : null}
            <div className="wc-theme-chips">
              {cluster.keywords.slice(0, 4).map((kw) => (
                <span key={`${cluster.id}-kw-${kw}`} className="wc-theme-chip">
                  {kw}
                </span>
              ))}
              {cluster.projects.slice(0, 2).map((proj) => (
                <span key={`${cluster.id}-proj-${proj.alias}`} className="wc-theme-proj">
                  {proj.label}
                </span>
              ))}
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}

function ThemesEvolutionPanel({
  themes,
  headingLevel = "h2",
}: {
  themes: WrappedThemesViewModel;
  headingLevel?: "h2" | "h3";
}) {
  if (themes.evolution.length === 0 || !themes.evolutionTitle) {
    return null;
  }
  const Heading = headingLevel;
  return (
    <section className="wc-panel" data-themes-evolution={themes.evolutionGranularity}>
      <Heading className="wc-panel-title">{themes.evolutionTitle}</Heading>
      <div className="wc-evo-grid">
        {themes.evolution.map((slot) => (
          <div key={slot.bucket} className="wc-evo-col" data-evo-bucket={slot.bucket}>
            <div className="wc-evo-bar-track">
              <div
                className="wc-evo-bar-fill"
                style={{
                  height: `${slot.barPct}%`,
                  background: slot.dominantColor ?? "var(--wc-track)",
                }}
              />
            </div>
            <span className="wc-evo-bucket">{slot.bucket}</span>
            <span className="wc-evo-dom">
              {slot.totalSessions > 0
                ? (slot.dominantTitle ?? String(slot.totalSessions))
                : t("无活跃")}
            </span>
          </div>
        ))}
      </div>
    </section>
  );
}

function DebugActsList({
  acts,
  withMarkers = true,
}: {
  acts: WrappedDebugActItem[];
  withMarkers?: boolean;
}) {
  return (
    <ol className="wc-act-list" data-debug-acts={withMarkers ? "true" : undefined}>
      {acts.map((act) => (
        <li
          key={act.kind}
          className={`wc-act-card is-${act.kind}`}
          data-debug-act={withMarkers ? act.kind : undefined}
        >
          <div className="wc-act-head">
            <span className="wc-act-step">
              {act.stepLabel} · {act.title}
            </span>
            <span className="wc-act-turn">{act.turnBadge}</span>
          </div>
          <p className="wc-act-excerpt">{act.excerpt}</p>
        </li>
      ))}
    </ol>
  );
}

function DebugVerdictBox({
  verdict,
  withMarker = true,
}: {
  verdict: WrappedDebugStoryViewModel["verdict"];
  withMarker?: boolean;
}) {
  return (
    <section className="wc-verdict-box" data-debug-verdict={withMarker ? "true" : undefined}>
      <div className="wc-verdict-head">
        <span className="wc-panel-title">{t("收官短评")}</span>
        <span className="wc-verdict-badge">{verdict.title}</span>
      </div>
      <p className="wc-verdict-summary">{verdict.summary}</p>
    </section>
  );
}

function HumanMomentsList({
  moments,
  withMarkers = true,
}: {
  moments: WrappedHumanMomentCardItem[];
  withMarkers?: boolean;
}) {
  return (
    <ul className="wc-moment-list" data-human-moments-list={withMarkers ? "true" : undefined}>
      {moments.map((moment) => {
        const metaParts = [moment.date, moment.sourceLabel, moment.projectLabel].filter(Boolean);
        const isMeltdown = moment.tag === "meltdown";
        return (
          <li
            key={moment.id}
            className={isMeltdown ? "wc-moment-card is-meltdown" : "wc-moment-card"}
            data-human-moment={withMarkers ? moment.id : undefined}
            data-human-moment-tag={moment.tag}
          >
            <div className="wc-moment-head">
              <span className={isMeltdown ? "wc-pill wc-pill--meltdown" : "wc-pill"}>
                {moment.badge}
              </span>
              <span className="wc-moment-meta">{metaParts.join(" · ")}</span>
            </div>
            <blockquote className="wc-moment-quote">“{moment.quote}”</blockquote>
            <p className="wc-moment-note">{moment.note}</p>
          </li>
        );
      })}
    </ul>
  );
}

export function ThemesCardBody({ data }: { data: WrappedViewModel }) {
  const { themes } = data;
  if (!themes) {
    return null;
  }

  return (
    <div className="wc-body" data-themes-granularity={themes.evolutionGranularity}>
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("探索方向与阶段演进")}</span>
          <span className="wc-pill wc-pill--subtle">{themes.clusteredNote}</span>
        </div>
        <h1 className="wc-card-title">{themes.title}</h1>
        <p className="wc-subtitle">{themes.subtitle}</p>
      </div>

      <ThemesListPanel themes={themes} />
      <ThemesEvolutionPanel themes={themes} />
    </div>
  );
}

export function DebugStoryCardBody({
  data,
  interactive = false,
}: {
  data: WrappedViewModel;
  interactive?: boolean;
}) {
  const { debugStory } = data;
  const [revealedActs, setRevealedActs] = useState(1);

  if (!debugStory) {
    return null;
  }

  const shownCount = interactive
    ? Math.min(Math.max(revealedActs, 1), debugStory.acts.length)
    : debugStory.acts.length;
  const isComplete = shownCount >= debugStory.acts.length;
  const metaParts = [debugStory.date, debugStory.sourceLabel, debugStory.projectLabel].filter(
    Boolean,
  );

  return (
    <div className="wc-body" data-debug-verdict-id={debugStory.verdict.id}>
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("硬核排障三幕剧")}</span>
          <span className="wc-pill wc-pill--subtle">{debugStory.verdict.title}</span>
          {interactive && !isComplete ? (
            <span className="wc-pill wc-pill--subtle" data-debug-reveal-progress="true">
              {t("逐幕揭晓 ({shown}/3)", { shown: shownCount })}
            </span>
          ) : null}
        </div>
        <h1 className="wc-card-title">{debugStory.title}</h1>
        <p className="wc-subtitle">
          {metaParts.join(" · ")} — {debugStory.statsLabel}
        </p>
      </div>

      <DebugActsList acts={debugStory.acts.slice(0, shownCount)} />

      {interactive && !isComplete ? (
        <div className="wc-reveal-bar" data-debug-reveal-controls="true">
          <button
            type="button"
            className="wc-reveal-btn is-primary"
            data-debug-reveal-next="true"
            onClick={() => setRevealedActs((prev) => Math.min(prev + 1, debugStory.acts.length))}
          >
            {shownCount === 1 ? t("揭晓第二幕 · 转折") : t("揭晓第三幕 · 破局")}
          </button>
          <button
            type="button"
            className="wc-reveal-btn"
            data-debug-reveal-all="true"
            onClick={() => setRevealedActs(debugStory.acts.length)}
          >
            {t("展开全部三幕")}
          </button>
        </div>
      ) : (
        <DebugVerdictBox verdict={debugStory.verdict} />
      )}

      <p className="wc-vocab-foot-note">{debugStory.candidateNote}</p>
    </div>
  );
}

export function HumanMomentsCardBody({ data }: { data: WrappedViewModel }) {
  const { humanMoments } = data;
  if (!humanMoments) {
    return null;
  }

  const cardItems = selectCardHumanMoments(humanMoments);
  const meltdownOnly = humanMoments.moments.length === 0 && humanMoments.meltdowns.length > 0;

  return (
    <div
      className="wc-body"
      data-human-moments-count={cardItems.length}
      data-meltdown-count={humanMoments.meltdownCount || undefined}
    >
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className={meltdownOnly ? "wc-pill wc-pill--meltdown" : "wc-pill"}>
            {meltdownOnly ? t("用户破防瞬间") : t("有趣人类发言录")}
          </span>
          {humanMoments.meltdownCountLabel ? (
            <span className="wc-pill wc-pill--meltdown">{humanMoments.meltdownCountLabel}</span>
          ) : null}
          <span className="wc-pill wc-pill--subtle">{humanMoments.candidateNote}</span>
        </div>
        <h1 className="wc-card-title">{humanMoments.title}</h1>
        <p className="wc-subtitle">{humanMoments.subtitle}</p>
      </div>

      <HumanMomentsList moments={cardItems} />
    </div>
  );
}

/** 浓缩长图内的「探索方向 + 排障三幕剧 + 有趣人类发言录」紧凑语义高光区块。 */
export function SemanticHighlightsLongSection({
  themes,
  debugStory,
  humanMoments,
}: {
  themes: WrappedThemesViewModel | null;
  debugStory: WrappedDebugStoryViewModel | null;
  humanMoments: WrappedHumanMomentsViewModel | null;
}) {
  if (!themes && !debugStory && !humanMoments) {
    return null;
  }

  return (
    <div className="wlp-stack" data-long-semantic-highlights="true">
      {themes ? (
        <div className="wlp-stack" data-long-themes="true">
          <div className="wlp-section-head">
            <div className="wc-pill-row">
              <span className="wc-pill">{t("探索方向与阶段演进")}</span>
              <span className="wc-pill wc-pill--subtle">{themes.clusteredNote}</span>
            </div>
            <p className="wc-subtitle">{themes.subtitle}</p>
          </div>
          <ThemesListPanel themes={themes} compact />
          <ThemesEvolutionPanel themes={themes} headingLevel="h3" />
        </div>
      ) : null}

      {debugStory ? (
        <div className="wlp-stack" data-long-debug-story="true">
          <div className="wlp-section-head">
            <div className="wc-pill-row">
              <span className="wc-pill">{t("硬核排障三幕剧")}</span>
              <span className="wc-pill wc-pill--subtle">{debugStory.verdict.title}</span>
            </div>
            <p className="wc-subtitle">
              {[debugStory.date, debugStory.sourceLabel, debugStory.projectLabel]
                .filter(Boolean)
                .join(" · ")}{" "}
              — {debugStory.statsLabel}
            </p>
          </div>
          <DebugActsList acts={debugStory.acts} withMarkers={false} />
          <DebugVerdictBox verdict={debugStory.verdict} withMarker={false} />
        </div>
      ) : null}

      {humanMoments ? (
        <div className="wlp-stack" data-long-human-moments="true">
          {humanMoments.moments.length > 0 ? (
            <>
              <div className="wlp-section-head">
                <div className="wc-pill-row">
                  <span className="wc-pill">{t("有趣人类发言录")}</span>
                  <span className="wc-pill wc-pill--subtle">{humanMoments.candidateNote}</span>
                </div>
              </div>
              <HumanMomentsList moments={humanMoments.moments} withMarkers={false} />
            </>
          ) : null}

          {humanMoments.meltdowns.length > 0 ? (
            <div className="wlp-stack" data-long-meltdowns="true">
              <div className="wlp-section-head">
                <div className="wc-pill-row">
                  <span className="wc-pill wc-pill--meltdown">{t("用户破防瞬间")}</span>
                  {humanMoments.meltdownCountLabel ? (
                    <span className="wc-pill wc-pill--subtle">
                      {humanMoments.meltdownCountLabel}
                    </span>
                  ) : null}
                </div>
              </div>
              <HumanMomentsList moments={humanMoments.meltdowns} withMarkers={false} />
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
