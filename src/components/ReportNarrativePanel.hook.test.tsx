import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { emptyReportTotals, weekDays } from "../lib/reportExtremeFixtures";
import {
  WORK_NOTES_PREFERENCE_STORAGE_KEY,
  serializeWorkNotesPreference,
} from "../lib/workNotesPreference";
import type {
  ReportDto,
  ReportNarrativeDto,
  ReportNarrativePreviewDto,
  ReportNarrativeProgressDto,
  ReportSemanticProgressDto,
} from "../types";
import { ReportPage } from "./ReportPage";

beforeAll(() => {
  if (typeof globalThis.ResizeObserver === "undefined") {
    globalThis.ResizeObserver = class {
      observe() {}
      unobserve() {}
      disconnect() {}
    };
  }
});

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

vi.mock("../report/capturePoster", () => ({
  capturePoster: () => Promise.resolve("data:image/png;base64,ZmFrZQ=="),
}));

vi.mock("../lib/copyReportImage", () => ({
  copyReportImage: () => Promise.resolve(),
}));

vi.mock("../lib/exportFile", () => ({
  exportImage: () => Promise.resolve(true),
}));

function sampleReport(): ReportDto {
  return {
    period_kind: "week",
    offset: 0,
    is_in_progress: false,
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    has_data: true,
    totals: { ...emptyReportTotals, total_tokens: 1_200_000, session_count: 6, cost: 3.2 },
    days: weekDays({ "2026-08-12": 1_200_000 }),
    sources: [{ name: "codex", pct: 100 }],
    models: ["gpt-5.1-codex"],
    insights: [],
    cursor_account: null,
    wrapped: {
      top_projects: [
        {
          name: "/Users/alice/my-repo",
          alias: "Project-01",
          total_tokens: 1_200_000,
          share_pct: 100,
          session_count: 6,
          cost: 3.2,
        },
      ],
      rhythm: null,
      circadian: null,
      late_night: null,
      persona: {
        id: "focused_craftsman",
        chronotype: "night_owl",
        active_days: 4,
        total_days: 7,
        longest_streak_days: 3,
        avg_tokens_per_session: 200_000,
        cache_hit_pct: 50,
        night_pct: 20,
        source_count: 1,
        project_count: 1,
        traits: [{ kind: "active_cadence", active_days: 4, total_days: 7 }],
      },
      cards_manifest: [
        { id: "cover", enabled: true },
        { id: "overview", enabled: true },
        { id: "persona", enabled: true },
      ],
    },
  };
}

function samplePreview(overrides: Partial<ReportNarrativePreviewDto> = {}): ReportNarrativePreviewDto {
  return {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    distilled_fingerprint: "fp-test-1",
    has_semantic_pack: true,
    engine_id: "grok",
    model: "",
    language: "zh-CN",
    writes_session_dir: true,
    estimated_calls: 3,
    estimated_secs: 40,
    estimated_input_tokens: 1200,
    estimated_output_tokens: 1300,
    estimated_cost: 0.0128,
    estimated_unpriced: false,
    dry_run_calls: [
      {
        call_id: "themes_evolution",
        prompt: "Dry-Run Call 1 Prompt with Project-01",
        estimated_input_tokens: 400,
        estimated_output_tokens: 450,
      },
      {
        call_id: "highlights_polish",
        prompt: "Dry-Run Call 2 Prompt with Project-01",
        estimated_input_tokens: 420,
        estimated_output_tokens: 500,
      },
      {
        call_id: "persona_closing",
        prompt: "Dry-Run Call 3 Prompt with Project-01",
        estimated_input_tokens: 380,
        estimated_output_tokens: 350,
      },
    ],
    cache_hit: false,
    cached: null,
    ...overrides,
  };
}

function sampleNarrative(overrides: Partial<ReportNarrativeDto> = {}): ReportNarrativeDto {
  return {
    period_key: "week:2026-08-10:2026-08-16",
    start_date: "2026-08-10",
    end_date: "2026-08-16",
    distilled_fingerprint: "fp-test-1",
    engine_id: "grok",
    model: "",
    language: "zh-CN",
    from_cache: false,
    themes: null,
    highlights: null,
    persona: {
      title: "星夜代码炼金师",
      description: "在静谧夜晚以精准节奏交付复杂系统。",
      traits: ["单测先行护航每次重构"],
      closing_quote: "少即是多，稳即是快。",
    },
    call_reports: [
      {
        call_id: "themes_evolution",
        status: "fallback",
        error: "grok stderr: unknown flag --json-schema",
      },
      { call_id: "highlights_polish", status: "success", error: null },
      { call_id: "persona_closing", status: "success", error: null },
    ],
    actual_input_tokens: 1500,
    actual_output_tokens: 420,
    actual_cost: 0.009,
    actual_unpriced: false,
    created_at: "2026-08-17T00:00:00Z",
    ...overrides,
  };
}

function seedDetectedEngine() {
  localStorage.setItem(
    WORK_NOTES_PREFERENCE_STORAGE_KEY,
    serializeWorkNotesPreference({
      engineId: "grok",
      models: {},
      language: "zh-CN",
      detected: [
        {
          id: "grok",
          program: "grok",
          writes_session_dir: true,
          installed: true,
          version: "1.2.0",
        },
      ],
    }),
  );
}

async function flushMicrotasks() {
  await act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });
}

describe("ReportNarrativePanel integration in ReportPage", () => {
  beforeEach(() => {
    localStorage.clear();
    invokeMock.mockReset();
    seedDetectedEngine();
  });

  afterEach(() => {
    vi.useRealTimers();
    cleanup();
  });

  it("is closed by default without calling preview_report_narrative, then expands Dry-Run, overlays narrative, shows raw stderr fallback, and switches back to pure local", async () => {
    const semanticDone: ReportSemanticProgressDto = {
      run_id: 1,
      period_key: "week:2026-08-10:2026-08-16",
      status: "done",
      done: 0,
      total: 0,
      error: "",
      result: null,
    };
    const narrativeDone: ReportNarrativeProgressDto = {
      run_id: 7,
      period_key: "week:2026-08-10:2026-08-16",
      status: "done",
      completed_calls: 3,
      total_calls: 3,
      current_step: null,
      error: "",
      result: sampleNarrative(),
    };

    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_report") return Promise.resolve(sampleReport());
      if (cmd === "start_report_semantic") return Promise.resolve(semanticDone);
      if (cmd === "preview_report_narrative") return Promise.resolve(samplePreview());
      if (cmd === "start_report_narrative") return Promise.resolve(narrativeDone);
      return Promise.resolve(null);
    });

    const { container } = render(<ReportPage />);
    await flushMicrotasks();

    // 1. 默认关闭，不触发任何 Stage 3 预览 IPC
    const panel = container.querySelector('[data-narrative-panel="true"]');
    expect(panel?.getAttribute("data-narrative-open")).toBe("false");
    expect(invokeMock).not.toHaveBeenCalledWith("preview_report_narrative", expect.anything());

    // 切到浓缩长图以同时观察编程人格卡片与总消耗数字
    const longModeBtn = Array.from(container.querySelectorAll("button")).find((btn) =>
      btn.textContent?.includes("浓缩长图"),
    );
    expect(longModeBtn).toBeTruthy();
    fireEvent.click(longModeBtn!);
    expect(container.textContent).toContain("专注匠人");
    expect(container.textContent).toContain("1.2M");

    // 2. 展开 AI 叙事增强面板 -> 自动加载 Dry-Run 与费用预估 + 写回会话提示
    const toggle = container.querySelector('[data-narrative-toggle="true"]') as HTMLButtonElement;
    fireEvent.click(toggle);
    await flushMicrotasks();

    expect(panel?.getAttribute("data-narrative-open")).toBe("true");
    expect(container.querySelector('[data-writes-session-note="true"]')).toBeTruthy();
    expect(container.querySelector('[data-narrative-estimate="true"]')).toBeTruthy();

    // 3. 展开 Dry-Run 脱敏预览并核对三轮提示词
    const dryRunToggle = container.querySelector('[data-dry-run-toggle="true"]') as HTMLButtonElement;
    fireEvent.click(dryRunToggle);
    const dryRunPreview = container.querySelector('[data-dry-run-preview="true"]');
    expect(dryRunPreview?.textContent).toContain("Dry-Run Call 1 Prompt with Project-01");
    expect(dryRunPreview?.textContent).toContain("Dry-Run Call 2 Prompt with Project-01");
    expect(dryRunPreview?.textContent).toContain("Dry-Run Call 3 Prompt with Project-01");

    // 4. 确认并生成 -> 叠加润色文案到编程人格与收官金句，数字 1.2M 原封不动，且透传失败 Call 的原始 stderr
    const startBtn = container.querySelector('[data-narrative-start="true"]') as HTMLButtonElement;
    fireEvent.click(startBtn);
    await flushMicrotasks();

    expect(container.textContent).toContain("星夜代码炼金师");
    expect(container.textContent).toContain("少即是多，稳即是快。");
    expect(container.textContent).toContain("1.2M");
    expect(container.querySelector('[data-narrative-stderr="themes_evolution"]')?.textContent).toBe(
      "grok stderr: unknown flag --json-schema",
    );

    // 5. 一键切回纯本地版本 -> 立刻恢复确定性称号，隐藏收官金句
    const switchLocalBtn = container.querySelector(
      '[data-narrative-local-switch="true"]',
    ) as HTMLButtonElement;
    fireEvent.click(switchLocalBtn);
    expect(container.textContent).toContain("专注匠人");
    expect(container.textContent).not.toContain("星夜代码炼金师");
    expect(container.querySelector('[data-narrative-closing-quote="true"]')).toBeNull();
  });

  it("supports cancelling an in-flight narrative run and surfacing CLI mutex errors", async () => {
    vi.useFakeTimers();
    const semanticDone: ReportSemanticProgressDto = {
      run_id: 1,
      period_key: "week:2026-08-10:2026-08-16",
      status: "done",
      done: 0,
      total: 0,
      error: "",
      result: null,
    };
    const runningProgress: ReportNarrativeProgressDto = {
      run_id: 11,
      period_key: "week:2026-08-10:2026-08-16",
      status: "running",
      completed_calls: 1,
      total_calls: 3,
      current_step: "highlights_polish",
      error: "",
      result: null,
    };
    const cancelledProgress: ReportNarrativeProgressDto = {
      ...runningProgress,
      status: "cancelled",
      current_step: null,
    };

    let cancelled = false;
    let rejectMutex = false;
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_report") return Promise.resolve(sampleReport());
      if (cmd === "start_report_semantic") return Promise.resolve(semanticDone);
      if (cmd === "preview_report_narrative") return Promise.resolve(samplePreview());
      if (cmd === "start_report_narrative") {
        if (rejectMutex) {
          return Promise.reject(
            new Error("工作纪要正在使用本机 CLI 生成，请等待完成或先取消工作纪要任务"),
          );
        }
        return Promise.resolve(runningProgress);
      }
      if (cmd === "cancel_report_narrative") {
        cancelled = true;
        return Promise.resolve(cancelledProgress);
      }
      if (cmd === "get_report_narrative_progress") {
        return Promise.resolve(cancelled ? cancelledProgress : runningProgress);
      }
      return Promise.resolve(null);
    });

    const { container } = render(<ReportPage />);
    await flushMicrotasks();

    fireEvent.click(container.querySelector('[data-narrative-toggle="true"]')!);
    await flushMicrotasks();

    // 启动运行中状态 -> 显示进度与取消按钮
    fireEvent.click(container.querySelector('[data-narrative-start="true"]')!);
    await flushMicrotasks();
    expect(container.querySelector('[data-narrative-progress="true"]')).toBeTruthy();

    // 点击取消 -> 调用 cancel_report_narrative 并展示已取消提示
    fireEvent.click(container.querySelector('[data-narrative-cancel="true"]')!);
    await flushMicrotasks();
    expect(invokeMock.mock.calls.some(([cmd]) => cmd === "cancel_report_narrative")).toBe(true);
    expect(container.querySelector('[data-narrative-cancelled="true"]')).toBeTruthy();

    // 互斥闸门拒绝 -> 清晰提示工作纪要运行中
    rejectMutex = true;
    fireEvent.click(container.querySelector('[data-narrative-start="true"]')!);
    await flushMicrotasks();
    expect(container.querySelector('[data-narrative-start-error="true"]')?.textContent).toContain(
      "工作纪要正在使用本机 CLI 生成",
    );
  });
});
