import { checkupConsequence, checkupProblem } from "../lib/instructionCopy";
import type { InstructionCheckupFinding, InstructionCheckupSeverity } from "../types";
import { SourceLabel } from "./SourceIcon";
import { t } from "../i18n/index";

const SEVERITY_LABEL: Record<InstructionCheckupSeverity, string> = {
  critical: "严重",
  high: "高",
  medium: "中",
  low: "低",
};

export function InstructionCheckup({ findings }: { findings: InstructionCheckupFinding[] }) {
  return (
    <section className="panel instruction-checkup">
      <div className="panel-head">
        <h2>{t("体检")}</h2>
      </div>
      {findings.length === 0 ? (
        <p className="instruction-checkup-ok">{t("未发现静默失效")}</p>
      ) : (
        <ul className="instruction-checkup-list">
          {findings.map((finding) => (
            <li
              key={`${finding.kind}:${finding.source}:${finding.display_path}`}
              className={`instruction-checkup-item severity-${finding.severity}`}
            >
              <div className="instruction-checkup-head">
                <em className="instruction-checkup-severity">{t(SEVERITY_LABEL[finding.severity])}</em>
                <strong>
                  <SourceLabel source={finding.source} fallback={finding.application} size={14} />
                </strong>
                {finding.display_path ? <span>{t(finding.display_path)}</span> : null}
              </div>
              <p className="instruction-checkup-problem">{checkupProblem(finding)}</p>
              <p className="instruction-checkup-consequence">{checkupConsequence(finding)}</p>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
