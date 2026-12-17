import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { Icon } from "../icons";
import { t, useI18n } from "../i18n/index";
import { humanStatus } from "../lib/format";
import {
  engineSelectLabel,
  installedWorkNoteEngines,
  loadWorkNotesPreference,
  resolveWorkNotesEngine,
  saveWorkNotesPreference,
  type WorkNotesPreference,
} from "../lib/workNotesPreference";
import type {
  DetectedEngine,
  ReportNarrativeDto,
  ReportNarrativeParams,
  ReportNarrativePreviewDto,
  ReportNarrativeProgressDto,
  ReportPeriod,
} from "../types";
import {
  ReportNarrativeEstimateCard,
  ReportNarrativeStatusSection,
} from "./ReportNarrativeBody";
import { Spinner } from "./Spinner";
import { Button } from "./ui/Button";
import { Select } from "./ui/Select";

type ReportNarrativePanelProps = {
  period: ReportPeriod;
  periodKey: string;
  semanticFingerprint: string | null;
  semanticRunning: boolean;
  disabled: boolean;
  activeNarrative: ReportNarrativeDto | null;
  narrativeEnabled: boolean;
  onNarrativeChange: (dto: ReportNarrativeDto | null, enabled: boolean) => void;
};

export function ReportNarrativePanel({
  period,
  periodKey,
  semanticFingerprint,
  semanticRunning,
  disabled,
  activeNarrative,
  narrativeEnabled,
  onNarrativeChange,
}: ReportNarrativePanelProps) {
  const { locale } = useI18n();
  const [open, setOpen] = useState(false);
  const [dryRunOpen, setDryRunOpen] = useState(false);
  const [preference, setPreference] = useState<WorkNotesPreference>(loadWorkNotesPreference);
  const [detecting, setDetecting] = useState(false);
  const [detectError, setDetectError] = useState<string | null>(null);
  const [previewState, setPreviewState] = useState<{
    scope: string;
    data: ReportNarrativePreviewDto | null;
    error: string | null;
  } | null>(null);
  const [progress, setProgress] = useState<ReportNarrativeProgressDto | null>(null);
  const [startError, setStartError] = useState<string | null>(null);
  const pollTimerRef = useRef<number | null>(null);
  const activeRunIdRef = useRef<number | null>(null);

  const installed = useMemo(
    () => installedWorkNoteEngines(preference.detected),
    [preference.detected],
  );
  const engineId = resolveWorkNotesEngine(preference.engineId, installed);
  const selectedEngine = installed.find((item) => item.id === engineId) ?? null;
  const model = engineId ? (preference.models[engineId] ?? "") : "";
  const running = progress?.status === "running";
  const previewScope = `${periodKey}\0${engineId ?? ""}\0${model.trim()}\0${locale}\0${semanticFingerprint ?? ""}`;
  const previewReady = previewState?.scope === previewScope;
  const preview = previewReady ? previewState.data : null;
  const previewError = previewReady ? previewState.error : null;
  const previewLoading = open && engineId != null && !previewReady;

  function persistPreference(next: WorkNotesPreference) {
    saveWorkNotesPreference(next);
    setPreference(next);
  }

  // 组件卸载（含切周期重建或离开报告页）时清理轮询并取消仍在跑的 CLI 任务，避免孤儿占用互斥闸门。
  useEffect(() => {
    return () => {
      if (pollTimerRef.current !== null) {
        window.clearTimeout(pollTimerRef.current);
        pollTimerRef.current = null;
      }
      if (activeRunIdRef.current !== null) {
        activeRunIdRef.current = null;
        void invoke("cancel_report_narrative").catch(() => undefined);
      }
    };
  }, []);

  // 仅在用户显式展开面板且已检测到可用本机 CLI 引擎时拉取 Dry-Run 审计与费用预估。
  useEffect(() => {
    if (!open || !engineId) {
      return;
    }
    let cancelled = false;
    const params: ReportNarrativeParams = {
      period,
      engine_id: engineId,
      model: model.trim(),
      language: locale,
      force: false,
    };
    void invoke<ReportNarrativePreviewDto>("preview_report_narrative", { params })
      .then((next) => {
        if (!cancelled) {
          setPreviewState({ scope: previewScope, data: next, error: null });
        }
      })
      .catch((caught: unknown) => {
        if (!cancelled) {
          setPreviewState({ scope: previewScope, data: null, error: humanStatus(caught) });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [open, engineId, model, locale, period, previewScope]);

  function schedulePoll(expectedRunId: number) {
    if (pollTimerRef.current !== null) {
      window.clearTimeout(pollTimerRef.current);
    }
    pollTimerRef.current = window.setTimeout(() => {
      void invoke<ReportNarrativeProgressDto>("get_report_narrative_progress")
        .then((next) => {
          if (activeRunIdRef.current !== expectedRunId || next.run_id !== expectedRunId) {
            return;
          }
          setProgress(next);
          if (next.status === "running") {
            schedulePoll(expectedRunId);
            return;
          }
          activeRunIdRef.current = null;
          if (next.status === "done" && next.result) {
            onNarrativeChange(next.result, true);
          }
        })
        .catch((caught: unknown) => {
          if (activeRunIdRef.current !== expectedRunId) {
            return;
          }
          activeRunIdRef.current = null;
          setStartError(humanStatus(caught));
        });
    }, 240);
  }

  function handleDetectEngines() {
    setDetecting(true);
    setDetectError(null);
    void invoke<DetectedEngine[]>("detect_work_note_engines")
      .then((detected) => {
        persistPreference({ ...preference, detected });
      })
      .catch((caught: unknown) => {
        setDetectError(humanStatus(caught));
      })
      .finally(() => {
        setDetecting(false);
      });
  }

  function handleStart(force: boolean) {
    if (!engineId || running) {
      return;
    }
    setStartError(null);
    const params: ReportNarrativeParams = {
      period,
      engine_id: engineId,
      model: model.trim(),
      language: locale,
      force,
    };
    void invoke<ReportNarrativeProgressDto>("start_report_narrative", { params })
      .then((initial) => {
        setProgress(initial);
        if (initial.status === "done" && initial.result) {
          activeRunIdRef.current = null;
          onNarrativeChange(initial.result, true);
          return;
        }
        if (initial.status === "running") {
          activeRunIdRef.current = initial.run_id;
          schedulePoll(initial.run_id);
        }
      })
      .catch((caught: unknown) => {
        setStartError(humanStatus(caught));
      });
  }

  function handleCancel() {
    if (!running) {
      return;
    }
    void invoke<ReportNarrativeProgressDto>("cancel_report_narrative")
      .then((next) => {
        activeRunIdRef.current = null;
        setProgress(next);
      })
      .catch((caught: unknown) => {
        setStartError(humanStatus(caught));
      });
  }

  return (
    <section
      className="report-narrative-panel"
      data-narrative-panel="true"
      data-narrative-open={open ? "true" : "false"}
    >
      <button
        type="button"
        className={open ? "report-narrative-toggle is-open" : "report-narrative-toggle"}
        aria-expanded={open}
        disabled={disabled}
        data-narrative-toggle="true"
        onClick={() => setOpen((prev) => !prev)}
      >
        <span className="report-narrative-toggle-title">
          <span className="report-narrative-icon" aria-hidden="true">
            <Icon name="sparkles" size={13} />
          </span>
          <span>{t("AI 叙事增强")}</span>
          {narrativeEnabled && activeNarrative ? (
            <span className="report-narrative-badge is-active">{t("已叠加")}</span>
          ) : (
            <span className="report-narrative-badge">{t("可选")}</span>
          )}
        </span>
        <span
          className={open ? "report-narrative-caret is-open" : "report-narrative-caret"}
          aria-hidden="true"
        >
          <Icon name="chevronDown" size={13} />
        </span>
      </button>

      {open ? (
        <div className="report-narrative-body" data-narrative-body="true">
          <p className="report-narrative-desc">
            {t("复用本机已装 CLI 纪要引擎执行固定 3-Call 脱敏润色，不改任何统计数字。")}
          </p>

          {installed.length === 0 ? (
            <div className="report-narrative-empty">
              <p className="report-narrative-note">
                {t("尚未检测到可用的本机 CLI 引擎，请先检测。")}
              </p>
              <Button disabled={detecting || disabled} onClick={handleDetectEngines}>
                {detecting ? t("正在检测…") : t("检测本机 CLI")}
              </Button>
              {detectError ? (
                <p className="report-narrative-error" role="alert">
                  {detectError}
                </p>
              ) : null}
            </div>
          ) : (
            <>
              <div className="report-narrative-field">
                <label className="report-narrative-label">{t("本机 CLI 引擎")}</label>
                <div className="report-narrative-engine-row">
                  <Select
                    ariaLabel={t("本机 CLI 引擎")}
                    value={engineId ?? ""}
                    options={installed.map((item) => ({
                      value: item.id,
                      label: engineSelectLabel(item),
                    }))}
                    translate={false}
                    disabled={running || disabled}
                    onChange={(nextEngine) =>
                      persistPreference({ ...preference, engineId: nextEngine })
                    }
                  />
                  <Button
                    disabled={detecting || running || disabled}
                    onClick={handleDetectEngines}
                  >
                    {detecting ? t("检测中…") : t("重检")}
                  </Button>
                </div>
                {selectedEngine?.writes_session_dir ? (
                  <p className="report-narrative-warn" data-writes-session-note="true">
                    {t("该引擎会写回本机会话目录，码表会自动打「码表生成」标记且不从 KPI 扣除。")}
                  </p>
                ) : null}
              </div>

              <div className="report-narrative-field">
                <label
                  className="report-narrative-label"
                  htmlFor="report-narrative-model-input"
                >
                  {t("模型覆盖（留空用引擎默认）")}
                </label>
                <input
                  id="report-narrative-model-input"
                  className="report-narrative-input"
                  type="text"
                  value={model}
                  disabled={running || disabled}
                  placeholder={t("默认模型")}
                  onChange={(event) => {
                    if (!engineId) return;
                    persistPreference({
                      ...preference,
                      models: { ...preference.models, [engineId]: event.target.value },
                    });
                  }}
                />
              </div>

              {semanticRunning ? (
                <p className="report-narrative-note">
                  {t("本机对话语义仍在分析，完成后将自动刷新脱敏蒸馏包。")}
                </p>
              ) : null}

              {previewLoading ? (
                <div className="report-narrative-loading">
                  <Spinner size={12} />
                  <span>{t("正在生成脱敏 Dry-Run 预览与费用预估…")}</span>
                </div>
              ) : null}

              {previewError ? (
                <p className="report-narrative-error" role="alert">
                  {previewError}
                </p>
              ) : null}

              {preview ? (
                <ReportNarrativeEstimateCard
                  preview={preview}
                  dryRunOpen={dryRunOpen}
                  onToggleDryRun={() => setDryRunOpen((prev) => !prev)}
                />
              ) : null}

              <ReportNarrativeStatusSection
                preview={preview}
                previewLoading={previewLoading}
                progress={progress}
                startError={startError}
                running={running}
                disabled={disabled}
                activeNarrative={activeNarrative}
                narrativeEnabled={narrativeEnabled}
                onStart={handleStart}
                onCancel={handleCancel}
                onApplyCached={(cached) => onNarrativeChange(cached, true)}
                onToggleLocal={() => onNarrativeChange(activeNarrative, !narrativeEnabled)}
              />
            </>
          )}
        </div>
      ) : null}
    </section>
  );
}
