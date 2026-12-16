import { useMemo, useState } from "react";
import { Icon } from "../icons";
import { formatBytes, formatClock, formatCompact } from "../lib/format";
import { instructionImbalanceNote } from "../lib/instructionCopy";
import type { InstructionImbalance, InstructionInvestment } from "../types";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function InstructionInsight({
  investments,
  imbalances,
}: {
  investments: InstructionInvestment[];
  imbalances: InstructionImbalance[];
}) {
  const [showEmpty, setShowEmpty] = useState(false);

  const { activeRows, hiddenCount, maxTokens, maxBytes } = useMemo(() => {
    const active = investments.filter((row) => row.loaded_bytes > 0 || row.total_tokens > 0);
    const maxTok = Math.max(1, ...investments.map((row) => row.total_tokens));
    const maxByte = Math.max(1, ...investments.map((row) => row.loaded_bytes));
    return {
      activeRows: active,
      hiddenCount: investments.length - active.length,
      maxTokens: maxTok,
      maxBytes: maxByte,
    };
  }, [investments]);

  const visibleRows = showEmpty || activeRows.length === 0 ? investments : activeRows;

  return (
    <section className="panel instruction-insight">
      <div className="panel-head">
        <div>
          <h2>{t("投入与用量")}</h2>
          <p className="panel-note">{t("对照已加载指令的字节数和本机用量。久未修改不是问题。")}</p>
        </div>
        {hiddenCount > 0 && activeRows.length > 0 ? (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => setShowEmpty((current) => !current)}
          >
            {showEmpty
              ? t("收起列表")
              : t("显示无用量且未配置来源（{v0}）", { v0: hiddenCount })}
          </Button>
        ) : null}
      </div>
      {imbalances.length > 0 ? (
        <ul className="instruction-insight-imbalances">
          {imbalances.map((item) => (
            <li key={item.source}>
              <Icon name="alertTriangle" size={14} />
              <span>{instructionImbalanceNote(item.note)}</span>
            </li>
          ))}
        </ul>
      ) : null}
      <div className="instruction-insight-table">
        <div className="instruction-insight-header" aria-hidden="true">
          <span>{t("来源")}</span>
          <span>{t("已加载体积")}</span>
          <span>{t("最后修改")}</span>
          <span>{t("本机用量")}</span>
        </div>
        <ul className="instruction-insight-list">
          {visibleRows.map((row) => {
            const bytesPct = row.loaded_bytes > 0 ? Math.max(4, Math.round((row.loaded_bytes / maxBytes) * 100)) : 0;
            const tokensPct = row.total_tokens > 0 ? Math.max(4, Math.round((row.total_tokens / maxTokens) * 100)) : 0;
            return (
              <li key={row.source} className="instruction-insight-row">
                <strong>
                  <SourceLabel source={row.source} fallback={row.application} size={14} />
                </strong>
                <div className="instruction-insight-metric">
                  <span>{formatBytes(row.loaded_bytes)}</span>
                  <span className="instruction-metric-bar is-bytes" aria-hidden="true">
                    <span style={{ width: `${bytesPct}%` }} />
                  </span>
                </div>
                <span className="instruction-insight-time">{formatClock(row.modified_at)}</span>
                <div className="instruction-insight-metric is-right">
                  <span>{formatCompact(row.total_tokens)} tok</span>
                  <span className="instruction-metric-bar is-tokens" aria-hidden="true">
                    <span style={{ width: `${tokensPct}%` }} />
                  </span>
                </div>
              </li>
            );
          })}
        </ul>
      </div>
    </section>
  );
}
