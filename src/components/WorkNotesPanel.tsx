import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useRef, useState } from "react";
import { humanStatus } from "../lib/format";
import { useWorkNotesProgress } from "../lib/useWorkNotesProgress";
import {
  clampWorkNotesCustomRange,
  thisWeekStartDate,
  todayDateValue,
  workNotesCustomPickerBounds,
  workNotesRangeCopy,
  workNotesRangePayload,
} from "../lib/workNotesRange";
import {
  engineSelectLabel,
  installedWorkNoteEngines,
  loadWorkNotesPreference,
  resolveWorkNotesEngine,
  saveWorkNotesPreference,
  workNotesDtoForLanguage,
  workNotesLanguage,
  type WorkNotesPreference,
} from "../lib/workNotesPreference";
import { workNotesGateText } from "../lib/workNotesCopy";
import {
  WORK_NOTES_SCENE_PRESETS,
  applyScenePreset,
  scenePresetBody,
} from "../lib/workNotesSessions";
import type { WorkNotesPreviewDto, WorkNotesRangeKind, WorkNotesSessionRef } from "../types";
import { EmptyState } from "./EmptyState";
import { WorkNotesEstimateStrip } from "./WorkNotesEstimateStrip";
import { WorkNotesHistory } from "./WorkNotesHistory";
import { WorkNotesSessionPicker } from "./WorkNotesSessionPicker";
import { WorkNotesShare } from "./WorkNotesShare";
import { WorkNotesFailures, WorkNotesProgress, WorkNotesUsage } from "./WorkNotesStatus";
import { Button } from "./ui/Button";
import { DatePicker } from "./ui/DatePicker";
import { Segmented } from "./ui/Segmented";
import { Select } from "./ui/Select";
import { t } from "../i18n/index";

const RANGE_OPTIONS = [
  { value: "today" as const, label: "今天" },
  { value: "this_week" as const, label: "本周" },
  { value: "this_month" as const, label: "本月" },
  { value: "custom" as const, label: "区间" },
];

export function WorkNotesPanel() {
  const [rangeKind, setRangeKind] = useState<WorkNotesRangeKind>("this_week");
  const [customFrom, setCustomFrom] = useState(() => thisWeekStartDate());
  const [customTo, setCustomTo] = useState(() => todayDateValue());
  const [preview, setPreview] = useState<WorkNotesPreviewDto | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewLoading, setPreviewLoading] = useState(true);
  const [startError, setStartError] = useState<string | null>(null);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [extraInstructions, setExtraInstructions] = useState("");
  const [debouncedExtra, setDebouncedExtra] = useState("");
  const [preference, setPreference] = useState(loadWorkNotesPreference);
  const extraSyncRef = useRef("");
  const previewScopeRef = useRef("");
  const [pollRev, setPollRev] = useState(0);
  const progress = useWorkNotesProgress(pollRev);
  const running = progress?.status === "running";

  const range = useMemo(
    () => workNotesRangePayload(rangeKind, customFrom, customTo),
    [customFrom, customTo, rangeKind],
  );
  const copy = workNotesRangeCopy(rangeKind);
  const customBounds = workNotesCustomPickerBounds(customFrom, customTo);
  const installed = useMemo(
    () => installedWorkNoteEngines(preference.detected),
    [preference.detected],
  );
  const engineId = resolveWorkNotesEngine(preference.engineId, installed);
  const language = preference.language;
  const model = engineId ? (preference.models[engineId] ?? "") : "";
  const selectedEngine = installed.find((engine) => engine.id === engineId) ?? null;
  const listed = preview?.sessions ?? [];
  const generateDisabled =
    running ||
    previewLoading ||
    previewError !== null ||
    preview == null ||
    listed.length === 0 ||
    engineId == null;
  const rawDto = progress?.status === "done" ? progress.result : null;
  const progressDto =
    rawDto &&
    preview &&
    rawDto.start_date === preview.start_date &&
    rawDto.end_date === preview.end_date
      ? workNotesDtoForLanguage(rawDto, language)
      : null;
  const dto = progressDto ?? workNotesDtoForLanguage(preview?.cached, language);

  function persist(next: WorkNotesPreference) {
    saveWorkNotesPreference(next);
    setPreference(next);
  }

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedExtra(extraInstructions), 200);
    return () => window.clearTimeout(timer);
  }, [extraInstructions]);

  const extraSyncKey = `${range.kind}:${range.from ?? ""}:${range.to ?? ""}:${engineId ?? ""}:${language}`;

  useEffect(() => {
    const scope = `${extraSyncKey}\0${model}`;
    const scopeChanged = previewScopeRef.current !== scope;
    previewScopeRef.current = scope;
    if (scopeChanged) {
      setPreview(null);
      setPreviewLoading(true);
      setPreviewError(null);
      setPickerOpen(false);
    }
    let cancelled = false;
    void invoke<WorkNotesPreviewDto>("preview_work_notes", {
      range,
      engineId,
      model: model.trim() === "" ? null : model.trim(),
      extraInstructions: debouncedExtra,
      language,
    })
      .then((next) => {
        if (cancelled) {
          return;
        }
        setPreview(next);
        if (extraSyncRef.current !== extraSyncKey) {
          extraSyncRef.current = extraSyncKey;
          if (next.cached) {
            setExtraInstructions(next.cached.extra_instructions);
          }
        }
      })
      .catch((caught: unknown) => {
        if (!cancelled) {
          setPreview(null);
          setPreviewError(humanStatus(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setPreviewLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [debouncedExtra, engineId, extraSyncKey, language, model, range]);

  function resetGenerated() {
    setPickerOpen(false);
    setStartError(null);
    setExtraInstructions("");
  }

  function startFromPicker(sessions: WorkNotesSessionRef[], confirmed: boolean) {
    if (engineId == null) {
      return;
    }
    persist({ ...preference, engineId });
    setStartError(null);
    void invoke("start_work_notes", {
      range,
      engineId,
      model: model.trim() === "" ? null : model.trim(),
      extraInstructions,
      confirmed,
      sessions,
      language,
    })
      .then(() => {
        setPickerOpen(false);
        setPollRev((value) => value + 1);
      })
      .catch((caught: unknown) => {
        setStartError(humanStatus(caught));
      });
  }

  function stop() {
    void invoke("cancel_work_notes")
      .then(() => {
        setPollRev((value) => value + 1);
      })
      .catch((caught: unknown) => {
        setStartError(humanStatus(caught));
      });
  }

  const emptyHint =
    preview && preview.skipped_sparse > 0
      ? t("已略过 {v0} 个零星会话", { v0: preview.skipped_sparse })
      : t(copy.emptyHint);
  const jobError = progress?.status === "error" ? progress.error : startError;
  const cancelled = progress?.status === "cancelled";

  return (
    <div className="work-notes">
      <div className="work-notes-head">
        <div className="work-notes-range">
          <Segmented
            value={rangeKind}
            options={RANGE_OPTIONS}
            ariaLabel={t("工作纪要区间")}
            disabled={running}
            onChange={(next) => {
              if (next === "custom") {
                const seeded = clampWorkNotesCustomRange(
                  preview?.start_date ?? thisWeekStartDate(),
                  preview?.end_date ?? todayDateValue(),
                );
                setCustomFrom(seeded.from);
                setCustomTo(seeded.to);
              }
              setRangeKind(next);
              resetGenerated();
            }}
          />
          {rangeKind === "custom" ? (
            <div className="work-notes-custom-range">
              <DatePicker
                ariaLabel={t("区间起始日")}
                value={customFrom}
                min={customBounds.fromMin}
                max={customBounds.fromMax}
                disabled={running || previewLoading}
                onChange={(day) => {
                  const nextRange = clampWorkNotesCustomRange(day, customTo, new Date(), "from");
                  setCustomFrom(nextRange.from);
                  setCustomTo(nextRange.to);
                  resetGenerated();
                }}
              />
              <span>{t("至")}</span>
              <DatePicker
                ariaLabel={t("区间结束日")}
                value={customTo}
                min={customBounds.toMin}
                max={customBounds.toMax}
                disabled={running || previewLoading}
                onChange={(day) => {
                  const nextRange = clampWorkNotesCustomRange(customFrom, day, new Date(), "to");
                  setCustomFrom(nextRange.from);
                  setCustomTo(nextRange.to);
                  resetGenerated();
                }}
              />
            </div>
          ) : null}
        </div>
        {installed.length > 0 && engineId ? (
          <div className="work-notes-engine">
            <Select
              ariaLabel={t("纪要引擎")}
              value={engineId}
              options={installed.map((engine) => ({
                value: engine.id,
                label: engineSelectLabel(engine),
              }))}
              disabled={running}
              align="left"
              onChange={(next) => {
                persist({ ...preference, engineId: next });
                resetGenerated();
              }}
            />
            <Select
              ariaLabel={t("输出语言")}
              value={language}
              options={[
                { value: "zh-CN", label: t("中文") },
                { value: "en", label: "English" },
              ]}
              disabled={running}
              align="left"
              onChange={(next) => {
                persist({ ...preference, language: workNotesLanguage(next) });
              }}
            />
            <label className="work-notes-model">
              <span>{t("模型")}</span>
              <input
                value={model}
                placeholder={t("默认")}
                aria-label={t("纪要模型")}
                disabled={running}
                onChange={(event) => {
                  persist({
                    ...preference,
                    engineId,
                    models: { ...preference.models, [engineId]: event.target.value },
                  });
                }}
              />
            </label>
          </div>
        ) : null}
        <div className="work-notes-actions">
          {running ? (
            <Button variant="danger" onClick={stop}>
              {t("停止")}</Button>
          ) : (
            <Button variant="accent" disabled={generateDisabled} onClick={() => setPickerOpen(true)}>
              {cancelled ? t("继续生成") : t("生成")}
            </Button>
          )}
        </div>
      </div>
      <p className="work-notes-help">
        {selectedEngine
          ? selectedEngine.writes_session_dir
            ? t("以只读、禁用工具的方式运行。会在你的会话记录里留下一条。点生成后先勾选会话。")
            : t("以只读、禁用工具的方式运行。点生成后先勾选要总结的会话。")
          : copy.help}
      </p>
      <label className="work-notes-extra">
        <span className="work-notes-extra-label">{t("补充指令")}</span>
        <textarea
          value={extraInstructions}
          onChange={(event) => setExtraInstructions(event.target.value)}
          placeholder={t("例如：我是后端，重点讲架构改动，别提 CSS")}
          rows={3}
          disabled={running}
          aria-label={t("补充指令")}
        />
        <div className="work-notes-presets">
          {WORK_NOTES_SCENE_PRESETS.map((preset) => (
            <Button
              key={preset.id}
              variant="text"
              disabled={running}
              onClick={() =>
                setExtraInstructions((current) =>
                  applyScenePreset(current, scenePresetBody(preset, language)),
                )
              }
            >
              {t(preset.label)}
            </Button>
          ))}
        </div>
      </label>
      {previewError ? (
        <EmptyState icon="alertTriangle" tone="warn" title={t("无法读取区间")} hint={previewError} />
      ) : null}
      {previewLoading ? <p className="work-notes-scale">{t("正在统计会话数…")}</p> : null}
      {!previewLoading && preview && !previewError ? <WorkNotesEstimateStrip preview={preview} /> : null}
      {!previewLoading && preview?.message ? (
        <p
          className={
            preview.gate === "rejected" ? "work-notes-gate-reject" : "work-notes-gate-confirm"
          }
        >
          {workNotesGateText(preview.message)}
        </p>
      ) : null}
      {running && progress ? <WorkNotesProgress status={progress} /> : null}
      {cancelled ? (
        <p className="work-notes-progress">
          {t("已停止。已完成的会话摘要还在，再次生成不会重复调用。")}</p>
      ) : null}
      {jobError && !pickerOpen ? (
        <EmptyState icon="alertTriangle" tone="warn" title={t("生成失败")} hint={workNotesGateText(jobError)} />
      ) : null}
      {dto && dto.failures.length > 0 ? <WorkNotesFailures dto={dto} /> : null}
      {!previewLoading &&
      !jobError &&
      !previewError &&
      preview &&
      listed.length === 0 &&
      !dto &&
      !running ? (
        <EmptyState icon="notes" title={t("这段时间没有可总结的会话")} hint={emptyHint} />
      ) : null}
      {preference.detected.length === 0 ? (
        <EmptyState
          icon="notes"
          title={t("还没有检测本机纪要引擎")}
          hint={t("请到设置 → 数据里点「检测」。选项只列出本机已安装的 CLI。")}
        />
      ) : null}
      {preference.detected.length > 0 && installed.length === 0 ? (
        <EmptyState
          icon="notes"
          title={t("本机没有可用的纪要引擎")}
          hint={t("没有找到已安装的纪要引擎。装好后再点「检测」。")}
        />
      ) : null}
      {!previewLoading &&
      !jobError &&
      !previewError &&
      !dto &&
      !running &&
      !cancelled &&
      listed.length > 0 &&
      installed.length > 0 ? (
        <EmptyState icon="notes" title={t("还没有生成工作纪要")} hint={t("点生成后勾选要总结的会话。")} />
      ) : null}
      {dto && !dto.has_data && dto.failed_count === 0 ? (
        <EmptyState
          icon="notes"
          title={t("这段时间没有可总结的会话")}
          hint={
            dto.skipped_sparse > 0 ? t("已略过 {v0} 个零星会话", { v0: dto.skipped_sparse }) : t(copy.emptyHint)
          }
        />
      ) : null}
      {dto?.has_data ? <WorkNotesShare dto={dto} /> : null}
      {dto ? <WorkNotesUsage dto={dto} /> : null}
      <WorkNotesHistory currentEngineId={engineId} />
      {pickerOpen && preview && engineId ? (
        <WorkNotesSessionPicker
          sessions={listed}
          range={range}
          engineId={engineId}
          model={model}
          extraInstructions={extraInstructions}
          language={language}
          initialPreview={preview}
          startError={startError}
          onClose={() => {
            setPickerOpen(false);
            setStartError(null);
          }}
          onConfirm={startFromPicker}
        />
      ) : null}
    </div>
  );
}
