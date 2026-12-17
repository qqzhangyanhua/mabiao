import { t } from "../i18n/index";
import { formatCompact, formatUsdAmount } from "../lib/format";
import type {
  ReportNarrativeCallId,
  ReportNarrativeDto,
  ReportNarrativePreviewDto,
  ReportNarrativeProgressDto,
} from "../types";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";

export function callStepLabel(callId: ReportNarrativeCallId): string {
  switch (callId) {
    case "themes_evolution":
      return t("Call 1 · 探索方向与演进");
    case "highlights_polish":
      return t("Call 2 · 排障三幕剧与人类高光");
    case "persona_closing":
      return t("Call 3 · 编程人格与收官金句");
    default: {
      const exhausted: never = callId;
      return exhausted;
    }
  }
}

type ReportNarrativeEstimateCardProps = {
  preview: ReportNarrativePreviewDto;
  dryRunOpen: boolean;
  onToggleDryRun: () => void;
};

export function ReportNarrativeEstimateCard({
  preview,
  dryRunOpen,
  onToggleDryRun,
}: ReportNarrativeEstimateCardProps) {
  return (
    <div className="report-narrative-estimate" data-narrative-estimate="true">
      <div className="report-narrative-estimate-row">
        <span>{t("固定 3 次调用 · 约 {secs} 秒", { secs: preview.estimated_secs })}</span>
        <span>
          {preview.estimated_cost != null && !preview.estimated_unpriced
            ? t("预估 {cost}", { cost: formatUsdAmount(preview.estimated_cost) })
            : t("预估费用未定价")}
        </span>
      </div>
      <div className="report-narrative-estimate-sub">
        {t("预计输入 {input} / 输出 {output} tokens", {
          input: formatCompact(preview.estimated_input_tokens),
          output: formatCompact(preview.estimated_output_tokens),
        })}
      </div>

      <button
        type="button"
        className="report-narrative-dryrun-btn"
        aria-expanded={dryRunOpen}
        data-dry-run-toggle="true"
        onClick={onToggleDryRun}
      >
        {dryRunOpen ? t("收起 Dry-Run 脱敏预览") : t("展开 Dry-Run 脱敏预览")}
      </button>

      {dryRunOpen ? (
        <div className="report-narrative-dryrun" data-dry-run-preview="true">
          <p className="report-narrative-note">
            {t("以下为将发往本机 CLI 的完整脱敏外发负载（无代码块、无密钥、无真实项目名）：")}
          </p>
          {preview.dry_run_calls.map((call) => (
            <div
              key={call.call_id}
              className="report-narrative-dryrun-call"
              data-dry-run-call={call.call_id}
            >
              <div className="report-narrative-dryrun-head">
                <span>{callStepLabel(call.call_id)}</span>
                <span>
                  ~{call.estimated_input_tokens}/{call.estimated_output_tokens} tok
                </span>
              </div>
              <pre className="report-narrative-pre">{call.prompt}</pre>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

type ReportNarrativeStatusSectionProps = {
  preview: ReportNarrativePreviewDto | null;
  previewLoading: boolean;
  progress: ReportNarrativeProgressDto | null;
  startError: string | null;
  running: boolean;
  disabled: boolean;
  activeNarrative: ReportNarrativeDto | null;
  narrativeEnabled: boolean;
  onStart: (force: boolean) => void;
  onCancel: () => void;
  onApplyCached: (cached: ReportNarrativeDto) => void;
  onToggleLocal: () => void;
};

export function ReportNarrativeStatusSection({
  preview,
  previewLoading,
  progress,
  startError,
  running,
  disabled,
  activeNarrative,
  narrativeEnabled,
  onStart,
  onCancel,
  onApplyCached,
  onToggleLocal,
}: ReportNarrativeStatusSectionProps) {
  const displayedNarrative = activeNarrative ?? preview?.cached ?? null;
  const fallbackReports = displayedNarrative
    ? displayedNarrative.call_reports.filter((item) => item.status === "fallback")
    : [];

  return (
    <>
      <div className="report-narrative-actions">
        {running ? (
          <>
            <div className="report-narrative-progress-box">
              <div className="report-narrative-progress" data-narrative-progress="true">
                <Spinner size={12} />
                <span>
                  {t("正在润色 ({done}/{total})", {
                    done: progress?.completed_calls ?? 0,
                    total: progress?.total_calls ?? 3,
                  })}
                  {progress?.current_step ? ` · ${callStepLabel(progress.current_step)}` : ""}
                </span>
              </div>
              <div className="report-narrative-steps" aria-hidden="true">
                {Array.from({ length: progress?.total_calls ?? 3 }, (_, idx) => {
                  const doneCount = progress?.completed_calls ?? 0;
                  const cls =
                    idx < doneCount
                      ? "report-narrative-step is-done"
                      : idx === doneCount
                        ? "report-narrative-step is-active"
                        : "report-narrative-step";
                  return <span key={idx} className={cls} />;
                })}
              </div>
            </div>
            <Button data-narrative-cancel="true" onClick={onCancel}>
              {t("取消")}
            </Button>
          </>
        ) : (
          <>
            {preview?.cached && !activeNarrative ? (
              <Button
                variant="accent"
                disabled={disabled}
                data-narrative-apply-cache="true"
                onClick={() => {
                  if (preview.cached) {
                    onApplyCached(preview.cached);
                  }
                }}
              >
                {t("应用已缓存叙事")}
              </Button>
            ) : null}
            <Button
              variant={preview?.cached && !activeNarrative ? undefined : "accent"}
              disabled={disabled || previewLoading || !preview}
              data-narrative-start="true"
              onClick={() => onStart(Boolean(preview?.cached || activeNarrative))}
            >
              {preview?.cached || activeNarrative ? t("重新生成") : t("确认并生成")}
            </Button>
          </>
        )}

        {activeNarrative ? (
          <Button
            disabled={running || disabled}
            data-narrative-local-switch="true"
            onClick={onToggleLocal}
          >
            {narrativeEnabled ? t("切回纯本地版本") : t("恢复 AI 叙事版")}
          </Button>
        ) : null}
      </div>

      {progress?.status === "cancelled" ? (
        <p className="report-narrative-note" data-narrative-cancelled="true" role="status">
          {t("已取消叙事增强，当前保留纯本地确定性文案。")}
        </p>
      ) : null}

      {progress?.status === "error" && progress.error ? (
        <p className="report-narrative-error" role="alert">
          {progress.error}
        </p>
      ) : null}

      {startError ? (
        <p className="report-narrative-error" data-narrative-start-error="true" role="alert">
          {startError}
        </p>
      ) : null}

      {activeNarrative ? (
        <div className="report-narrative-usage" data-narrative-usage="true">
          <span>
            {activeNarrative.from_cache
              ? t("已命中本地派生缓存")
              : t("实际消耗：{input} 输入 / {output} 输出 tokens", {
                  input: formatCompact(activeNarrative.actual_input_tokens),
                  output: formatCompact(activeNarrative.actual_output_tokens),
                })}
          </span>
          {!activeNarrative.from_cache && activeNarrative.actual_cost != null ? (
            <span> · {formatUsdAmount(activeNarrative.actual_cost)}</span>
          ) : null}
        </div>
      ) : null}

      {fallbackReports.length > 0 ? (
        <div className="report-narrative-fallbacks" data-narrative-fallbacks="true" role="alert">
          <p className="report-narrative-warn">
            {t("部分区块生成失败，已自动回退为纯本地确定性文案：")}
          </p>
          {fallbackReports.map((item) => (
            <div key={item.call_id} className="report-narrative-fallback-item">
              <span className="report-narrative-fallback-title">
                {callStepLabel(item.call_id)}
              </span>
              {item.error ? (
                <pre className="report-narrative-stderr" data-narrative-stderr={item.call_id}>
                  {item.error}
                </pre>
              ) : null}
            </div>
          ))}
        </div>
      ) : null}
    </>
  );
}
