import { useState } from "react";
import { projectLabel } from "../lib/format";
import { highlightSnippetParts } from "../lib/instructionSummary";
import type { InstructionOverlapHint } from "../types";
import { EmptyState } from "./EmptyState";
import { Button } from "./ui/Button";
import { Select } from "./ui/Select";
import { t } from "../i18n/index";

const INITIAL_CAP = 12;

export function InstructionOverlap({
  selectedProject,
  projects,
  hints,
  onProjectChange,
}: {
  selectedProject: string | null;
  projects: string[];
  hints: InstructionOverlapHint[];
  onProjectChange: (project: string) => void;
}) {
  const [expandedProject, setExpandedProject] = useState<string | null>(null);
  const projectKey = selectedProject ?? "__none__";
  const expanded = expandedProject === projectKey;

  const visibleHints = expanded ? hints : hints.slice(0, INITIAL_CAP);
  const remaining = hints.length - visibleHints.length;

  return (
    <section className="panel instruction-overlap">
      <div className="panel-head">
        <div>
          <div className="instruction-section-title">
            <h2>{t("与项目规则交叉")}</h2>
            {hints.length > 0 ? (
              <span className="instruction-count-pill">{t("共 {v0} 条共现", { v0: hints.length })}</span>
            ) : null}
          </div>
          <p className="panel-note">{t("两侧出现相同关键词并不等于已经冲突，请对照原文自行判断。")}</p>
        </div>
        {projects.length > 0 ? (
          <Select
            value={selectedProject ?? ""}
            options={projects.map((path) => ({ value: path, label: projectLabel(path) }))}
            ariaLabel={t("比对项目")}
            align="right"
            onChange={onProjectChange}
          />
        ) : null}
      </div>
      {projects.length === 0 ? (
        <EmptyState
          compact
          title={t("没有可比对的项目")}
          hint={t("有消耗记录且目录还在的项目会出现在这里。")}
        />
      ) : hints.length === 0 ? (
        <EmptyState
          compact
          title={t("没有共现关键词")}
          hint={t("中文词按连续三字以上匹配，并滤掉常见虚词；英文词至少四个字母。共现不等于已经冲突。")}
        />
      ) : (
        <>
          <ul className="instruction-overlap-list">
            {visibleHints.map((hint) => (
              <li
                key={`${hint.keyword}:${hint.global_display_path}:${hint.project_display_path}`}
                className="instruction-overlap-item"
              >
                <p className="instruction-overlap-keyword">
                  {t("两侧都提到了「{v0}」，请自行判断是否相互制约。", { v0: hint.keyword })}
                </p>
                <div className="instruction-overlap-pair">
                  <blockquote>
                    <span>
                      {hint.global_application} · {hint.global_display_path}
                    </span>
                    <p>
                      <HighlightedSnippet text={hint.global_snippet} keyword={hint.keyword} />
                    </p>
                  </blockquote>
                  <blockquote>
                    <span>{hint.project_display_path}</span>
                    <p>
                      <HighlightedSnippet text={hint.project_snippet} keyword={hint.keyword} />
                    </p>
                  </blockquote>
                </div>
              </li>
            ))}
          </ul>
          {hints.length > INITIAL_CAP ? (
            <div className="instruction-overlap-footer">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                onClick={() =>
                  setExpandedProject((current) => (current === projectKey ? null : projectKey))
                }
              >
                {expanded ? t("收起列表") : t("展开其余 {v0} 条", { v0: remaining })}
              </Button>
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}

function HighlightedSnippet({ text, keyword }: { text: string; keyword: string }) {
  return (
    <>
      {highlightSnippetParts(text, keyword).map((part, index) =>
        part.hit ? (
          <mark key={index} className="instruction-snippet-hit">
            {part.text}
          </mark>
        ) : (
          <span key={index}>{part.text}</span>
        ),
      )}
    </>
  );
}
