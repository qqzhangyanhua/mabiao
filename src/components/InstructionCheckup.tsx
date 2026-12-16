import { Icon } from "../icons";
import { checkupConsequence, checkupProblem } from "../lib/instructionCopy";
import { findCheckupTarget, type CheckupTarget } from "../lib/instructionSummary";
import type {
  GlobalInstructionSourceRow,
  InstructionCheckupFinding,
  InstructionCheckupSeverity,
} from "../types";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

const SEVERITY_LABEL: Record<InstructionCheckupSeverity, string> = {
  critical: "严重",
  high: "高",
  medium: "中",
  low: "低",
};

export function InstructionCheckup({
  findings,
  sources = [],
  onLocate,
}: {
  findings: InstructionCheckupFinding[];
  sources?: GlobalInstructionSourceRow[];
  onLocate?: (target: CheckupTarget) => void;
}) {
  return (
    <section className="panel instruction-checkup">
      <div className="panel-head">
        <div className="instruction-section-title">
          <h2>{t("体检")}</h2>
          {findings.length > 0 ? (
            <span className="instruction-count-pill">{t("{v0} 项待关注", { v0: findings.length })}</span>
          ) : null}
        </div>
      </div>
      {findings.length === 0 ? (
        <div className="instruction-checkup-ok">
          <Icon name="checkCircle" size={15} />
          <span>{t("未发现静默失效")}</span>
        </div>
      ) : (
        <ul className="instruction-checkup-list">
          {findings.map((finding) => {
            const target = onLocate ? findCheckupTarget(finding, sources) : null;
            return (
              <li
                key={`${finding.kind}:${finding.source}:${finding.display_path}`}
                className={`instruction-checkup-item severity-${finding.severity}`}
              >
                <div className="instruction-checkup-top">
                  <div className="instruction-checkup-head">
                    <em className="instruction-checkup-severity">
                      {t(SEVERITY_LABEL[finding.severity])}
                    </em>
                    <strong>
                      <SourceLabel source={finding.source} fallback={finding.application} size={14} />
                    </strong>
                    {finding.display_path ? (
                      <span className="instruction-checkup-path">{t(finding.display_path)}</span>
                    ) : null}
                  </div>
                  {target && onLocate ? (
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      onClick={() => onLocate(target)}
                    >
                      {target.kind === "memory"
                        ? t("查看记忆")
                        : target.kind === "file"
                          ? t("定位文件")
                          : t("定位来源")}
                    </Button>
                  ) : null}
                </div>
                <p className="instruction-checkup-problem">{checkupProblem(finding)}</p>
                <p className="instruction-checkup-consequence">{checkupConsequence(finding)}</p>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
