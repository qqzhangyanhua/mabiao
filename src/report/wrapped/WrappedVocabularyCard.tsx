import { useState } from "react";
import { t } from "../../i18n/index";
import type {
  WrappedCatchphraseItem,
  WrappedLanguageItem,
  WrappedViewModel,
  WrappedVocabularyViewModel,
} from "../../lib/wrappedCopy";

function VocabularyCatchphrasesPanel({
  catchphrases,
  headingLevel = "h2",
  withMarker = false,
}: {
  catchphrases: WrappedCatchphraseItem[];
  headingLevel?: "h2" | "h3";
  withMarker?: boolean;
}) {
  if (catchphrases.length === 0) {
    return null;
  }
  const Heading = headingLevel;
  return (
    <section className="wc-panel" data-vocab-catchphrases={withMarker ? "true" : undefined}>
      <Heading className="wc-panel-title">{t("AI 口头禅")}</Heading>
      <ul className="wc-catchphrase-list">
        {catchphrases.slice(0, 5).map((item) => (
          <li key={item.id} className="wc-catchphrase-item">
            <span>“{item.label}”</span>
            <span className="wc-catchphrase-count">×{item.count}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function VocabularyLanguagesPanel({
  languages,
  headingLevel = "h2",
  withMarker = false,
}: {
  languages: WrappedLanguageItem[];
  headingLevel?: "h2" | "h3";
  withMarker?: boolean;
}) {
  if (languages.length === 0) {
    return null;
  }
  const maxLangPct = Math.max(...languages.map((lang) => lang.sharePct), 1);
  const Heading = headingLevel;
  return (
    <section className="wc-panel" data-vocab-languages={withMarker ? "true" : undefined}>
      <Heading className="wc-panel-title">{t("提及编程语言")}</Heading>
      <ul className="wc-lang-list">
        {languages.slice(0, 4).map((lang) => (
          <li key={lang.name} className="wc-lang-row">
            <div className="wc-lang-meta">
              <span className="wc-lang-name">{lang.name}</span>
              <span className="wc-lang-val">
                {lang.count} · {lang.sharePct}%
              </span>
            </div>
            <div className="wc-project-track">
              <div
                className="wc-project-fill"
                style={{
                  width: `${Math.max(10, Math.round((lang.sharePct / maxLangPct) * 100))}%`,
                }}
              />
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}

function VocabularyFootNote({ vocabulary }: { vocabulary: WrappedVocabularyViewModel }) {
  return (
    <p className="wc-vocab-foot-note">
      {vocabulary.filteredNote
        ? `${vocabulary.coverageNote} · ${vocabulary.filteredNote}`
        : vocabulary.coverageNote}
    </p>
  );
}

export function VocabularyCardBody({ data }: { data: WrappedViewModel }) {
  const { vocabulary } = data;
  const [selectedKey, setSelectedKey] = useState<string | null>(null);

  if (!vocabulary) {
    return null;
  }

  const activeTerm =
    vocabulary.terms.find((term) => term.key === selectedKey) ?? vocabulary.terms[0] ?? null;

  return (
    <div className="wc-body" data-vocab-style={vocabulary.promptStyle.id}>
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("高频词与口头禅")}</span>
          <span className="wc-pill wc-pill--subtle">{vocabulary.promptStyle.title}</span>
        </div>
        <h1 className="wc-card-title">{vocabulary.title}</h1>
        <p className="wc-subtitle">{vocabulary.subtitle}</p>
      </div>

      <section className="wc-panel" data-vocab-terms="true">
        <h2 className="wc-panel-title">{t("高频技术词")}</h2>
        <div className="wc-vocab-cloud" role="group" aria-label={t("高频技术词")}>
          {vocabulary.terms.slice(0, 12).map((term) => {
            const isSelected = activeTerm?.key === term.key;
            return (
              <button
                key={term.key}
                type="button"
                aria-pressed={isSelected}
                data-vocab-term={term.key}
                className={`wc-vocab-chip is-tier-${term.weightTier}${isSelected ? " is-selected" : ""}`}
                onClick={() => setSelectedKey(term.key)}
              >
                <span>{term.label}</span>
                <span className="wc-vocab-chip-count">{term.count}</span>
              </button>
            );
          })}
        </div>
        {activeTerm ? (
          <div className="wc-vocab-detail" data-vocab-term-detail="true" role="status">
            <span className="wc-vocab-detail-term">{activeTerm.label}</span>
            <span className="wc-vocab-detail-meta">{activeTerm.detailLabel}</span>
          </div>
        ) : null}
      </section>

      <VocabularyCatchphrasesPanel catchphrases={vocabulary.catchphrases} withMarker />
      <VocabularyLanguagesPanel languages={vocabulary.languages} withMarker />

      <section className="wc-panel" data-vocab-prompt-style="true">
        <h2 className="wc-panel-title">{t("提问风格画像")}</h2>
        <p className="wc-vocab-style-desc">{vocabulary.promptStyle.description}</p>
        <div className="wc-kpi-grid wc-kpi-grid--3">
          {vocabulary.promptStyle.kpis.map((kpi) => (
            <div key={kpi.label} className="wc-kpi wc-kpi--compact">
              <span className="wc-kpi-label">{kpi.label}</span>
              <span className="wc-kpi-value">{kpi.value}</span>
            </div>
          ))}
        </div>
      </section>

      <VocabularyFootNote vocabulary={vocabulary} />
    </div>
  );
}

/** 浓缩长图内的「高频词与口头禅」紧凑区块。 */
export function VocabularyLongSection({ vocabulary }: { vocabulary: WrappedVocabularyViewModel }) {
  const hasCatchphrases = vocabulary.catchphrases.length > 0;
  const hasLanguages = vocabulary.languages.length > 0;

  return (
    <div className="wlp-stack" data-long-vocabulary="true">
      <div className="wlp-section-head">
        <div className="wc-pill-row">
          <span className="wc-pill">{t("高频词与口头禅")}</span>
          <span className="wc-pill wc-pill--subtle">{vocabulary.promptStyle.title}</span>
        </div>
        <p className="wc-subtitle">{vocabulary.promptStyle.description}</p>
      </div>

      <div className="wc-panel">
        <h3 className="wc-panel-title">{t("高频技术词")}</h3>
        <div className="wc-vocab-cloud">
          {vocabulary.terms.slice(0, 14).map((term) => (
            <span key={term.key} className={`wc-vocab-chip is-tier-${term.weightTier}`}>
              <span>{term.label}</span>
              <span className="wc-vocab-chip-count">{term.count}</span>
            </span>
          ))}
        </div>
      </div>

      {hasCatchphrases || hasLanguages ? (
        <div className={hasCatchphrases && hasLanguages ? "wlp-two-col" : "wlp-stack"}>
          <VocabularyCatchphrasesPanel catchphrases={vocabulary.catchphrases} headingLevel="h3" />
          <VocabularyLanguagesPanel languages={vocabulary.languages} headingLevel="h3" />
        </div>
      ) : null}

      <VocabularyFootNote vocabulary={vocabulary} />
    </div>
  );
}
