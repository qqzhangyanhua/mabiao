import type { Ref } from "react";
import { t } from "../../i18n/index";
import type { WrappedAnnualCompactViewModel } from "../../lib/wrappedAnnualCompact";
import { SOURCE_LEVEL_OPACITY } from "../../lib/wrappedHeatmap";
import { MABIAO_SITE_URL } from "../posterFrame";
import { shouldShowBarLabel } from "../posterTypes";
import { resolveWrappedSkin, type WrappedSkinId } from "./skinRegistry";

type WrappedAnnualCompactPosterProps = {
  data: WrappedAnnualCompactViewModel;
  skinId: WrappedSkinId;
  posterRef?: Ref<HTMLElement | null>;
};

function showEnglishSubtitle(title: string, englishTitle: string): boolean {
  return title.trim().toUpperCase() !== englishTitle.trim().toUpperCase();
}

function PersonaEmblem({ skinId }: { skinId: WrappedSkinId }) {
  const gradId = `wab-emblem-${skinId}`;
  const c1 =
    skinId === "wrapped-daylight"
      ? "#2563eb"
      : skinId === "wrapped-editorial"
        ? "#c2410c"
        : skinId === "wrapped-terminal"
          ? "#34d399"
          : "#22d3ee";
  const c2 =
    skinId === "wrapped-daylight"
      ? "#0d9488"
      : skinId === "wrapped-editorial"
        ? "#0f766e"
        : skinId === "wrapped-terminal"
          ? "#fbbf24"
          : "#a855f7";
  return (
    <svg width="56" height="56" viewBox="0 0 56 56" fill="none" aria-hidden="true">
      <defs>
        <linearGradient id={gradId} x1="6" y1="6" x2="50" y2="50" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor={c1} />
          <stop offset="100%" stopColor={c2} />
        </linearGradient>
      </defs>
      <path
        d="M10 19L4 14L8 25L12 24M46 19L52 14L48 25L44 24"
        stroke={`url(#${gradId})`}
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M28 6L44 14V29C44 39.5 36.8 46.5 28 50C19.2 46.5 12 39.5 12 29V14L28 6Z"
        fill={`url(#${gradId})`}
        fillOpacity="0.16"
        stroke={`url(#${gradId})`}
        strokeWidth="2.2"
        strokeLinejoin="round"
      />
      <path
        d="M28 13L38 18.5V28.5C38 35.5 33.4 40.2 28 42.8C22.6 40.2 18 35.5 18 28.5V18.5L28 13Z"
        stroke={`url(#${gradId})`}
        strokeWidth="1.4"
        strokeOpacity="0.8"
      />
      <path
        d="M28 19L31.4 25.6L38 29L31.4 32.4L28 39L24.6 32.4L18 29L24.6 25.6L28 19Z"
        fill={`url(#${gradId})`}
      />
    </svg>
  );
}

function LockIcon() {
  return (
    <svg className="wab-lock-icon" width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="3" y="7" width="10" height="7" rx="2" fill="currentColor" fillOpacity="0.22" stroke="currentColor" strokeWidth="1.5" />
      <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
    </svg>
  );
}

function ClockIcon() {
  return (
    <svg className="wab-meta-icon" width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="8" cy="8" r="6" stroke="currentColor" strokeWidth="1.4" />
      <path d="M8 4.8V8l2.2 1.4" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
    </svg>
  );
}

function SessionsIcon() {
  return (
    <svg className="wab-meta-icon" width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <rect x="3" y="2.5" width="10" height="11" rx="2" stroke="currentColor" strokeWidth="1.4" />
      <path d="M5.5 6h5M5.5 8.8h5M5.5 11.2h3" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
    </svg>
  );
}

function ModelIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <path
        d="M7.5 4.5a2.5 2.5 0 0 0-2.4 3.2A2.7 2.7 0 0 0 4 10a2.7 2.7 0 0 0 1.4 2.3A2.5 2.5 0 0 0 7.8 15.5H9.2V4.5H7.5ZM12.5 4.5a2.5 2.5 0 0 1 2.4 3.2A2.7 2.7 0 0 1 16 10a2.7 2.7 0 0 1-1.4 2.3 2.5 2.5 0 0 1-2.4 3.2H10.8V4.5h1.7Z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function TerminalIcon() {
  return (
    <svg width="17" height="17" viewBox="0 0 20 20" fill="none" aria-hidden="true">
      <rect x="2.5" y="3.5" width="15" height="13" rx="2.5" stroke="currentColor" strokeWidth="1.5" />
      <path d="M6.2 8l2.5 2.2-2.5 2.2M10.5 12.4h3.3" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function FlameIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M8.6 1.8c.4 2.1-1 3.3-1.8 4.4-.7 1-1 1.8-.6 2.7.5-1.1 1.4-1.5 2-1.7.1 1.4 1.2 2.2 1.2 3.7 0 1.3-1 2.4-2.2 2.4-1.4 0-2.4-1.1-2.4-2.6 0-.4.1-.8.2-1.2-1.3.9-2 2.1-2 3.5C3 14.5 5.2 15.5 8 15.5c3 0 5-2 5-4.9 0-3.4-2.3-6.6-4.4-8.8Z"
        fill="#fb923c"
      />
    </svg>
  );
}

function StarRow({ stars, skinId }: { stars: number; skinId: WrappedSkinId }) {
  const activeFill =
    skinId === "wrapped-daylight"
      ? "#2563eb"
      : skinId === "wrapped-editorial"
        ? "#c2410c"
        : skinId === "wrapped-terminal"
          ? "#34d399"
          : "#67e8f9";
  const mutedFill =
    skinId === "wrapped-daylight"
      ? "#cbd5e1"
      : skinId === "wrapped-editorial"
        ? "#d9cbb8"
        : skinId === "wrapped-terminal"
          ? "rgba(52, 211, 153, 0.25)"
          : "rgba(148, 163, 198, 0.3)";

  return (
    <div className="wab-stars-row" aria-label={`${stars}/5`}>
      <span className="wab-stars-pill">
        {[1, 2, 3, 4, 5].map((index) => (
          <svg key={index} width="11" height="11" viewBox="0 0 14 14" fill="none" aria-hidden="true">
            <path
              d="M7 1.4l1.65 3.35 3.7.54-2.67 2.6.63 3.68L7 9.83 3.69 11.57l.63-3.68L1.65 5.29l3.7-.54L7 1.4Z"
              fill={index <= stars ? activeFill : mutedFill}
            />
          </svg>
        ))}
      </span>
      <span className="wab-sparkle-pill" aria-hidden="true">
        <svg width="11" height="11" viewBox="0 0 14 14" fill="none">
          <path
            d="M7 1.5l1.3 4.2L12.5 7 8.3 8.3 7 12.5 5.7 8.3 1.5 7l4.2-1.3L7 1.5Z"
            fill="currentColor"
          />
        </svg>
      </span>
    </div>
  );
}

function CompactHeatmap({ rhythm }: { rhythm: WrappedAnnualCompactViewModel["rhythm"] }) {
  const cols = rhythm.heatmapColumns;
  if (cols.length === 0) return null;
  const cell = 8.4;
  const gap = 2.1;
  const step = cell + gap;
  const bottomPad = 14;
  const svgWidth = Math.max(cols.length * step - gap, 100);
  const svgHeight = 7 * step - gap + bottomPad;

  return (
    <svg
      className="wab-heatmap-svg"
      viewBox={`0 0 ${svgWidth.toFixed(1)} ${svgHeight.toFixed(1)}`}
      role="img"
      aria-label={rhythm.title}
      data-compact-rhythm-mode="heatmap"
    >
      {cols.map((column, colIndex) =>
        column.map((item, rowIndex) => {
          if (!item.inRange) return null;
          const x = colIndex * step;
          const y = rowIndex * step;
          const level = Math.min(Math.max(item.level, 0), 4);
          const sourceColor = rhythm.sourceMode && item.tokens > 0 && item.topSourceColor;
          return (
            <rect
              key={item.key}
              className={sourceColor ? "wab-heat-cell" : `wab-heat-cell is-l${level}`}
              x={x.toFixed(1)}
              y={y.toFixed(1)}
              width={cell}
              height={cell}
              rx={2}
              fill={sourceColor || undefined}
              fillOpacity={sourceColor ? SOURCE_LEVEL_OPACITY[level] : undefined}
            />
          );
        }),
      )}
      {rhythm.heatmapMonthLabels.map((mark) => (
        <text
          key={`${mark.colIndex}-${mark.label}`}
          className="wab-heat-month"
          x={(mark.colIndex * step).toFixed(1)}
          y={(7 * step + 10).toFixed(1)}
        >
          {mark.label}
        </text>
      ))}
    </svg>
  );
}

function CompactRhythmBars({
  rhythm,
  skinId,
}: {
  rhythm: WrappedAnnualCompactViewModel["rhythm"];
  skinId: WrappedSkinId;
}) {
  const { bars } = rhythm;
  if (bars.length === 0) return null;
  const max = Math.max(...bars.map((bar) => bar.tokens), 1);
  const peakIndex = bars.findIndex((bar) => bar.tokens > 0 && bar.tokens === max);
  const svgW = 548;
  const topPad = 14;
  const plotH = 52;
  const bottomPad = 16;
  const svgH = topPad + plotH + bottomPad;
  const gap = bars.length > 20 ? 3 : bars.length > 10 ? 6 : 12;
  const barW = Math.max(4, (svgW - gap * Math.max(bars.length - 1, 0)) / bars.length);
  const showAllValues = bars.length <= 7;
  const gradId = `wab-compact-bar-${skinId}`;
  const c1 =
    skinId === "wrapped-daylight"
      ? "#0d9488"
      : skinId === "wrapped-editorial"
        ? "#0f766e"
        : skinId === "wrapped-terminal"
          ? "#fbbf24"
          : "#38bdf8";
  const c2 =
    skinId === "wrapped-daylight"
      ? "#2563eb"
      : skinId === "wrapped-editorial"
        ? "#c2410c"
        : skinId === "wrapped-terminal"
          ? "#34d399"
          : "#a855f7";

  return (
    <svg
      className="wab-bars-svg"
      viewBox={`0 0 ${svgW} ${svgH}`}
      role="img"
      aria-label={rhythm.title}
      data-compact-rhythm-mode="bars"
    >
      <defs>
        <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={c2} />
          <stop offset="100%" stopColor={c1} />
        </linearGradient>
      </defs>
      {bars.map((bar, index) => {
        const isZero = bar.tokens <= 0;
        const isPeak = !isZero && index === peakIndex;
        const h = isZero ? 4 : Math.max(7, Math.round((bar.tokens / max) * plotH));
        const x = index * (barW + gap);
        const y = topPad + plotH - h;
        const cx = x + barW / 2;
        const showVal = !isZero && (showAllValues || isPeak);
        return (
          <g key={bar.key}>
            <rect
              className={isZero ? "wab-heat-cell is-l0" : isPeak ? "wab-heat-cell" : "wab-heat-cell is-l3"}
              x={x.toFixed(1)}
              y={y.toFixed(1)}
              width={barW.toFixed(1)}
              height={h}
              rx={Math.min(4, barW / 2)}
              fill={isPeak ? `url(#${gradId})` : undefined}
            />
            {showVal ? (
              <text className="wab-bar-val" x={cx.toFixed(1)} y={Math.max(10, y - 4).toFixed(1)} textAnchor="middle">
                {bar.tokensLabel}
              </text>
            ) : null}
            {shouldShowBarLabel(index, bars.length, 10) ? (
              <text className="wab-bar-label" x={cx.toFixed(1)} y={(topPad + plotH + 13).toFixed(1)} textAnchor="middle">
                {bar.label}
              </text>
            ) : null}
          </g>
        );
      })}
    </svg>
  );
}

export function WrappedAnnualCompactPoster({
  data,
  skinId,
  posterRef,
}: WrappedAnnualCompactPosterProps) {
  const skin = resolveWrappedSkin(skinId);
  const { hero, partners, highlight, languageHabits, efficiency, rhythm, footer } = data;

  return (
    <article
      ref={posterRef}
      id="wrapped-annual-compact"
      className={`wrapped-annual-compact ${skin.className}`}
      data-wrapped-annual-compact="true"
      data-wrapped-skin={skin.id}
    >
      <div className="wab-backdrop" aria-hidden="true" />

      <div className="wab-content">
        <header className="wab-head-group">
          <div className="wab-topbar">
            <div className="wab-topbar-left">
              <span className="wab-brand-pill" data-poster-brand-url="true">
                <svg width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <rect x="2" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
                  <rect x="9" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
                  <rect x="2" y="9" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.6" />
                  <rect x="9.5" y="9.5" width="4" height="4" rx="1" fill="currentColor" />
                </svg>
                <span>{MABIAO_SITE_URL}</span>
              </span>
              {data.signature ? (
                <span className="wab-sig-pill" data-poster-signature="true">
                  {data.signature}
                </span>
              ) : null}
            </div>
            <span className="wab-lock-pill" data-compact-privacy-badge="true">
              <LockIcon />
              <span>{data.privacyBadge}</span>
            </span>
          </div>
          <div className="wab-header">
            <div className="wab-header-left">
              <span className="wab-rewind-pill">{data.rewindBadge}</span>
              <h1 className="wab-title">{data.title}</h1>
            </div>
            {data.inProgressLabel ? (
              <div className="wab-header-right">
                <span className="wab-progress-pill">{data.inProgressLabel}</span>
              </div>
            ) : null}
          </div>
        </header>

        <section className="wab-card wab-hero">
          <div className="wab-hero-left">
            <div>
              <p className="wab-hero-kicker">{hero.kicker}</p>
              <p className="wab-hero-num">{hero.totalTokensLabel}</p>
            </div>
            <p className="wab-hero-analogy">{hero.analogyLabel}</p>
            <div className="wab-hero-meta">
              <span className="wab-meta-item">
                <ClockIcon />
                <span>{hero.activeDaysLabel}</span>
              </span>
              <span className="wab-meta-item">
                <SessionsIcon />
                <span>{hero.sessionsLabel}</span>
              </span>
              {hero.projectsLabel ? (
                <span className="wab-meta-item">· {hero.projectsLabel}</span>
              ) : null}
            </div>
          </div>

          <div className="wab-persona-box">
            <PersonaEmblem skinId={skin.id} />
            <p className="wab-persona-kicker">{hero.persona.kicker}</p>
            <h2 className="wab-persona-title">{hero.persona.title}</h2>
            <p className="wab-persona-en">{hero.persona.englishTitle}</p>
            <StarRow stars={hero.persona.stars} skinId={skin.id} />
          </div>
        </section>

        <div className="wab-bento">
          <section className="wab-card wab-bento-card" data-compact-card="partners">
            <div className="wab-card-head">
              <h2 className="wab-card-title">{partners.title}</h2>
              {showEnglishSubtitle(partners.title, partners.englishTitle) ? (
                <span className="wab-card-en">{partners.englishTitle}</span>
              ) : null}
            </div>
            <div className="wab-partners-body">
              <div className="wab-icon-pair">
                <span className="wab-icon-tile">
                  <ModelIcon />
                </span>
                <span className="wab-icon-tile wab-icon-tile--cyan">
                  <TerminalIcon />
                </span>
              </div>
              <div className="wab-partner-lines">
                <p className="wab-kv-line">
                  <span>{partners.topModelLabel}：</span>
                  <span className="wab-kv-val">{partners.topModelValue}</span>
                </p>
                <p className="wab-kv-line">
                  <span>{partners.topSourceLabel}：</span>
                  <span className="wab-kv-val">{partners.topSourceValue}</span>
                </p>
              </div>
            </div>
            <div className="wab-bar-block">
              <div className="wab-bar-meta">
                <span>{partners.barLabel}</span>
                <span className="wab-bar-pct">{partners.barPct}%</span>
              </div>
              <div className="wab-bar-track">
                <div
                  className="wab-bar-fill"
                  style={{ width: `${Math.max(4, partners.barPct)}%` }}
                />
              </div>
            </div>
          </section>

          <section className="wab-card wab-bento-card" data-compact-card="highlight">
            <div className="wab-card-head">
              <h2 className="wab-card-title">{highlight.title}</h2>
              {showEnglishSubtitle(highlight.title, highlight.englishTitle) ? (
                <span className="wab-card-en">{highlight.englishTitle}</span>
              ) : null}
            </div>
            <div className="wab-big-row">
              <p className="wab-big-num">{highlight.bigValue}</p>
              <div className="wab-big-side">
                <p className="wab-big-line1">{highlight.line1}</p>
                <p className="wab-big-line2">{highlight.line2}</p>
              </div>
            </div>
            <div className="wab-subpill">{highlight.pillText}</div>
          </section>

          <section className="wab-card wab-bento-card" data-compact-card="language_habits">
            <div className="wab-card-head">
              <h2 className="wab-card-title">{languageHabits.title}</h2>
              {showEnglishSubtitle(languageHabits.title, languageHabits.englishTitle) ? (
                <span className="wab-card-en">{languageHabits.englishTitle}</span>
              ) : null}
            </div>
            <div className="wab-tags">
              {languageHabits.tags.map((tag) => (
                <span key={tag} className="wab-tag">
                  {tag}
                </span>
              ))}
            </div>
            <div className="wab-habit-foot">
              <p className="wab-habit-main">
                {languageHabits.primaryLabel}：
                <strong className="wab-kv-val">{languageHabits.primaryValue}</strong>
              </p>
              <p className="wab-habit-sub">{languageHabits.secondaryText}</p>
            </div>
          </section>

          <section className="wab-card wab-bento-card" data-compact-card="efficiency">
            <div className="wab-card-head">
              <h2 className="wab-card-title">{efficiency.title}</h2>
              {showEnglishSubtitle(efficiency.title, efficiency.englishTitle) ? (
                <span className="wab-card-en">{efficiency.englishTitle}</span>
              ) : null}
            </div>
            <div className="wab-big-row">
              <p className="wab-big-num">{efficiency.bigValue}</p>
              <div className="wab-big-side">
                <p className="wab-big-line1">{efficiency.labelLine1}</p>
                <p className="wab-big-line2">{efficiency.labelLine2}</p>
              </div>
            </div>
            <div className="wab-eff-rows">
              <p className="wab-kv-line">
                <span>{efficiency.detail1Label}：</span>
                <span className="wab-kv-val">{efficiency.detail1Value}</span>
              </p>
              <p className="wab-kv-line">
                <span>{efficiency.detail2Label}：</span>
                <span className="wab-kv-val">{efficiency.detail2Value}</span>
              </p>
            </div>
          </section>
        </div>

        <section className="wab-card wab-rhythm" data-compact-card="rhythm">
          <div className="wab-rhythm-head">
            <div className="wab-card-head">
              <h2 className="wab-card-title">{rhythm.title}</h2>
              {showEnglishSubtitle(rhythm.title, rhythm.englishTitle) ? (
                <span className="wab-card-en">{rhythm.englishTitle}</span>
              ) : null}
            </div>
            <span className="wab-streak">
              <span>{rhythm.longestStreakLabel}</span>
              <FlameIcon />
            </span>
          </div>
          {rhythm.heatmapColumns.length > 0 ? (
            <CompactHeatmap rhythm={rhythm} />
          ) : (
            <CompactRhythmBars rhythm={rhythm} skinId={skin.id} />
          )}
          {rhythm.cursorHeatmapOverlay ? (
            <p className="wab-cursor-note">
              {t("热力图已叠加 Cursor 账号活跃，不计入上方本机总 Token 与活跃天数")}
            </p>
          ) : null}
        </section>

        <blockquote className="wab-quote" data-compact-quote="true">
          <span className="wab-quote-bar" aria-hidden="true" />
          <p className="wab-quote-text">“{footer.quote}”</p>
        </blockquote>

        <footer className="wab-foot">
          <span>{footer.leftMeta}</span>
          <span className="wab-foot-right">
            <span>{footer.rightMeta}</span>
            <span className="wab-brand-mark" aria-hidden="true">
              <svg width="14" height="14" viewBox="0 0 16 16" fill="none">
                <rect x="2" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.4" />
                <rect x="9" y="2" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.4" />
                <rect x="2" y="9" width="5" height="5" rx="1" stroke="currentColor" strokeWidth="1.4" />
                <rect x="9.5" y="9.5" width="4" height="4" rx="1" fill="currentColor" />
              </svg>
            </span>
          </span>
        </footer>
      </div>
    </article>
  );
}
