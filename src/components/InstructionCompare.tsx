import type { InstructionCrossDiff } from "../types";
import { EmptyState } from "./EmptyState";
import { t } from "../i18n/index";

export function InstructionCompare({ diffs }: { diffs: InstructionCrossDiff[] }) {
  return (
    <section className="panel instruction-compare">
      <div className="panel-head">
        <div>
          <div className="instruction-section-title">
            <h2>{t("跨工具差异")}</h2>
            {diffs.length > 0 ? (
              <span className="instruction-count-pill">{t("共 {v0} 项差异", { v0: diffs.length })}</span>
            ) : null}
          </div>
          <p className="panel-note">
            {t("只比较已加载且有正文的来源。主题词出现在部分来源、缺席于其余来源时列在这里。")}
          </p>
        </div>
      </div>
      {diffs.length === 0 ? (
        <EmptyState
          compact
          title={t("没有跨工具差异")}
          hint={t("至少两个来源都有已加载正文，且主题词不完全相同时才会列出。")}
        />
      ) : (
        <ul className="instruction-compare-list">
          {diffs.map((diff) => (
            <li key={diff.theme} className="instruction-compare-item">
              <p className="instruction-compare-theme">{t("「{v0}」", { v0: diff.theme })}</p>
              <div className="instruction-compare-row">
                <span className="instruction-compare-label">{t("出现在")}</span>
                <div className="instruction-compare-chips">
                  {diff.present_in.map((name) => (
                    <span key={name} className="instruction-compare-chip is-present">
                      {name}
                    </span>
                  ))}
                </div>
              </div>
              <div className="instruction-compare-row">
                <span className="instruction-compare-label">{t("未出现在")}</span>
                <div className="instruction-compare-chips">
                  {diff.absent_in.map((name) => (
                    <span key={name} className="instruction-compare-chip is-absent">
                      {name}
                    </span>
                  ))}
                </div>
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
