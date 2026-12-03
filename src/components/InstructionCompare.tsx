import type { InstructionCrossDiff } from "../types";
import { EmptyState } from "./EmptyState";

export function InstructionCompare({ diffs }: { diffs: InstructionCrossDiff[] }) {
  return (
    <section className="panel instruction-compare">
      <div className="panel-head">
        <div>
          <h2>跨工具差异</h2>
          <p className="panel-note">
            只比较已加载且有正文的来源。主题词出现在部分来源、缺席于其余来源时列在这里。
          </p>
        </div>
      </div>
      {diffs.length === 0 ? (
        <EmptyState
          compact
          title="没有跨工具差异"
          hint="至少两个来源都有已加载正文，且主题词不完全相同时才会列出。"
        />
      ) : (
        <ul className="instruction-compare-list">
          {diffs.map((diff) => (
            <li key={diff.theme} className="instruction-compare-item">
              <p className="instruction-compare-theme">「{diff.theme}」</p>
              <p>出现在 {diff.present_in.join("、")}</p>
              <p>未出现在 {diff.absent_in.join("、")}</p>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
