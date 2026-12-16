import { useState } from "react";
import { t } from "../../i18n/index";
import type {
  WrappedCatchphraseItem,
  WrappedFrequentPromptItem,
  WrappedLanguageItem,
  WrappedSlashCommandItem,
  WrappedViewModel,
  WrappedVocabularyViewModel,
} from "../../lib/wrappedCopy";

function VocabularyFrequentPromptsPanel({
  prompts,
  commands,
  headingLevel = "h2",
  withMarker = false,
  limit = 6,
}: {
  prompts: WrappedFrequentPromptItem[];
  commands: WrappedSlashCommandItem[];
  headingLevel?: "h2" | "h3";
  withMarker?: boolean;
  limit?: number;
}) {
  if (prompts.length === 0 && commands.length === 0) {
    return null;
  }
  const Heading = headingLevel;
  return (
    <section
      className="wc-panel"
      data-vocab-frequent-prompts={withMarker ? "true" : undefined}
    >
      {prompts.length > 0 ? (
        <>
          <Heading className="wc-panel-title">{t("你最常发给AI")}</Heading>
          <ul className="wc-prompt-list">
            {prompts.slice(0, limit).map((item) => (
              <li
                key={`${item.kind}:${item.label}`}
                className={`wc-prompt-pill is-${item.kind}`}
              >
                <span className="wc-prompt-text">“{item.label}”</span>
                <span className="wc-prompt-count">×{item.count}</span>
              </li>
            ))}
          </ul>
        </>
      ) : null}

      {commands.length > 0 ? (
        <div
          className={prompts.length > 0 ? "wc-slash-block has-divider" : "wc-slash-block"}
          data-vocab-slash-commands={withMarker ? "true" : undefined}
        >
          <span className="wc-panel-title">{t("高频 / 命令")}</span>
          <ul className="wc-slash-list">
            {commands.slice(0, 5).map((cmd) => (
              <li key={cmd.command} className="wc-slash-pill">
                <span className="wc-slash-name">{cmd.command}</span>
                <span className="wc-slash-count">×{cmd.count}</span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}

function CatchphraseColumn({
  title,
  items,
  tone,
  markerAttr,
  limit,
}: {
  title: string;
  items: WrappedCatchphraseItem[];
  tone: "user" | "ai";
  markerAttr?: "user" | "ai";
  limit: number;
}) {
  return (
    <div
      className={`wc-catch-col is-${tone}`}
      data-vocab-catchphrases={markerAttr === "user" ? "true" : undefined}
      data-vocab-ai-catchphrases={markerAttr === "ai" ? "true" : undefined}
    >
      <div className="wc-catch-head">
        <span className="wc-catch-dot" aria-hidden="true" />
        <span className="wc-panel-title">{title}</span>
      </div>
      <ul className="wc-catchphrase-list">
        {items.slice(0, limit).map((item) => (
          <li key={item.id} className={`wc-catchphrase-item is-${tone}`}>
            <span className="wc-catchphrase-label">“{item.label}”</span>
            <span className="wc-catchphrase-count">×{item.count}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function VocabularyCatchphrasesPanel({
  userCatchphrases,
  aiCatchphrases,
  withMarker = false,
  compact = false,
}: {
  userCatchphrases: WrappedCatchphraseItem[];
  aiCatchphrases: WrappedCatchphraseItem[];
  withMarker?: boolean;
  compact?: boolean;
}) {
  const hasUser = userCatchphrases.length > 0;
  const hasAi = aiCatchphrases.length > 0;
  if (!hasUser && !hasAi) {
    return null;
  }
  const dual = hasUser && hasAi;
  const limit = dual ? (compact ? 3 : 4) : 5;
  return (
    <section className={dual ? "wc-panel wc-catchphrase-panel is-dual" : "wc-panel wc-catchphrase-panel"}>
      <div className={dual ? "wc-catch-split" : "wc-catch-single"}>
        {hasUser ? (
          <CatchphraseColumn
            title={t("你的口头禅")}
            items={userCatchphrases}
            tone="user"
            markerAttr={withMarker ? "user" : undefined}
            limit={limit}
          />
        ) : null}
        {hasAi ? (
          <CatchphraseColumn
            title={t("AI 口头禅")}
            items={aiCatchphrases}
            tone="ai"
            markerAttr={withMarker ? "ai" : undefined}
            limit={limit}
          />
        ) : null}
      </div>
    </section>
  );
}

function VocabularyLanguagesPanel({
  languages,
  headingLevel = "h2",
  withMarker = false,
  limit = 4,
}: {
  languages: WrappedLanguageItem[];
  headingLevel?: "h2" | "h3";
  withMarker?: boolean;
  limit?: number;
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
        {languages.slice(0, limit).map((lang) => (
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

export function VocabularyCardBody({
  data,
  interactive = false,
}: {
  data: WrappedViewModel;
  interactive?: boolean;
}) {
  const { vocabulary } = data;
  const [selectedKey, setSelectedKey] = useState<string | null>(null);

  if (!vocabulary) {
    return null;
  }

  const activeTerm =
    vocabulary.terms.find((term) => term.key === selectedKey) ?? vocabulary.terms[0] ?? null;
  const hasPromptsOrCommands =
    vocabulary.frequentPrompts.length > 0 || vocabulary.slashCommands.length > 0;
  const hasRichSections =
    hasPromptsOrCommands &&
    (vocabulary.catchphrases.length > 0 || vocabulary.aiCatchphrases.length > 0);
  const termLimit = hasRichSections ? 9 : 12;
  const langLimit = hasRichSections ? 3 : 4;
  const habits = vocabulary.dialogueHabits;
  const habitMetaParts: string[] = [];
  if (habits && habits.nudgePct > 0) {
    habitMetaParts.push(`${t("短指令占比")} ${habits.nudgePct}%`);
  }
  if (habits && habits.assistantTurnCount > 0) {
    habitMetaParts.push(t("AI 回复 {n} 轮", { n: habits.assistantTurnCount }));
  }

  return (
    <div
      className={hasRichSections ? "wc-body wc-body--vocab-dense" : "wc-body"}
      data-vocab-style={vocabulary.promptStyle.id}
    >
      <div className="wc-card-head-block">
        <div className="wc-pill-row">
          {activeTerm ? <span className="wc-pill">{t("高频词与口头禅")}</span> : null}
          <span className="wc-pill wc-pill--subtle">{vocabulary.promptStyle.title}</span>
        </div>
        <h1 className="wc-card-title">{vocabulary.title}</h1>
        <p className="wc-subtitle">{vocabulary.intentSummary ?? vocabulary.subtitle}</p>
      </div>

      {activeTerm ? (
        <section className="wc-panel" data-vocab-terms="true">
          <h2 className="wc-panel-title">{t("高频技术词")}</h2>
          <div className="wc-vocab-cloud" role="group" aria-label={t("高频技术词")}>
            {vocabulary.terms.slice(0, termLimit).map((term) => {
              const isSelected = interactive && activeTerm.key === term.key;
              if (!interactive) {
                return (
                  <span
                    key={term.key}
                    data-vocab-term={term.key}
                    className={`wc-vocab-chip is-tier-${term.weightTier}`}
                  >
                    <span>{term.label}</span>
                    <span className="wc-vocab-chip-count">{term.count}</span>
                  </span>
                );
              }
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
          {interactive ? (
            <div className="wc-vocab-detail" data-vocab-term-detail="true" role="status">
              <span className="wc-vocab-detail-term">{activeTerm.label}</span>
              <span className="wc-vocab-detail-meta">{activeTerm.detailLabel}</span>
            </div>
          ) : null}
        </section>
      ) : null}

      <VocabularyFrequentPromptsPanel
        prompts={vocabulary.frequentPrompts}
        commands={vocabulary.slashCommands}
        withMarker
        limit={hasRichSections ? 5 : 6}
      />

      <VocabularyCatchphrasesPanel
        userCatchphrases={vocabulary.catchphrases}
        aiCatchphrases={vocabulary.aiCatchphrases}
        withMarker
        compact={hasRichSections}
      />

      {!hasRichSections ? (
        <VocabularyLanguagesPanel
          languages={vocabulary.languages}
          withMarker
          limit={langLimit}
        />
      ) : null}

      <section className="wc-panel" data-vocab-prompt-style="true">
        <div className="wc-panel-head">
          <h2 className="wc-panel-title">{t("提问风格画像")}</h2>
          {habitMetaParts.length > 0 ? (
            <span className="wc-vocab-habit-meta">{habitMetaParts.join(" · ")}</span>
          ) : null}
        </div>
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
    </div>
  );
}

/** 浓缩长图内的「高频词与口头禅」紧凑区块。 */
export function VocabularyLongSection({ vocabulary }: { vocabulary: WrappedVocabularyViewModel }) {
  const hasCatchphrases =
    vocabulary.catchphrases.length > 0 || vocabulary.aiCatchphrases.length > 0;
  const hasLanguages = vocabulary.languages.length > 0;
  const hasPromptsOrCommands =
    vocabulary.frequentPrompts.length > 0 || vocabulary.slashCommands.length > 0;
  const habits = vocabulary.dialogueHabits;
  const habitMetaParts: string[] = [];
  if (habits && habits.nudgePct > 0) {
    habitMetaParts.push(`${t("短指令占比")} ${habits.nudgePct}%`);
  }
  if (habits && habits.assistantTurnCount > 0) {
    habitMetaParts.push(t("AI 回复 {n} 轮", { n: habits.assistantTurnCount }));
  }

  return (
    <div className="wlp-stack" data-long-vocabulary="true">
      <div className="wlp-section-head">
        <div className="wc-pill-row">
          <span className="wc-pill">{vocabulary.title}</span>
          <span className="wc-pill wc-pill--subtle">{vocabulary.promptStyle.title}</span>
        </div>
        {vocabulary.intentSummary ? <p className="wc-subtitle">{vocabulary.intentSummary}</p> : null}
        <p className="wc-subtitle">{vocabulary.promptStyle.description}</p>
      </div>

      {vocabulary.terms.length > 0 ? (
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
      ) : null}

      {hasPromptsOrCommands ? (
        <VocabularyFrequentPromptsPanel
          prompts={vocabulary.frequentPrompts}
          commands={vocabulary.slashCommands}
          headingLevel="h3"
          limit={8}
        />
      ) : null}

      {hasCatchphrases ? (
        <VocabularyCatchphrasesPanel
          userCatchphrases={vocabulary.catchphrases}
          aiCatchphrases={vocabulary.aiCatchphrases}
        />
      ) : null}

      {hasLanguages ? (
        <VocabularyLanguagesPanel languages={vocabulary.languages} headingLevel="h3" />
      ) : null}

      <div className="wc-panel">
        <div className="wc-panel-head">
          <h3 className="wc-panel-title">{t("提问风格画像")}</h3>
          {habitMetaParts.length > 0 ? (
            <span className="wc-vocab-habit-meta">{habitMetaParts.join(" · ")}</span>
          ) : null}
        </div>
        <div className="wc-kpi-grid wc-kpi-grid--3">
          {vocabulary.promptStyle.kpis.map((kpi) => (
            <div key={kpi.label} className="wc-kpi wc-kpi--compact">
              <span className="wc-kpi-label">{kpi.label}</span>
              <span className="wc-kpi-value">{kpi.value}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
