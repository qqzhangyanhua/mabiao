import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../i18n";
import { setActiveLocale } from "../i18n/runtime";
import type {
  OpenTerminalResultDto,
  SessionCarryPreviewDto,
  SessionCarryResultDto,
  SessionCarryTargetOptionDto,
} from "../types";
import { SessionCarryControl } from "./SessionCarryControl";
import { SessionCarryDialog } from "./SessionCarryDialog";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const writeTextMock = vi.fn<(text: string) => Promise<void>>();

function sampleTargets(opencodeAvailable = false): SessionCarryTargetOptionDto[] {
  return [
    { target: "codex", available: true, mode: "pure_file" },
    { target: "grok", available: true, mode: "pure_file" },
    { target: "pi", available: true, mode: "pure_file" },
    { target: "omp", available: true, mode: "pure_file" },
    {
      target: "opencode",
      available: opencodeAvailable,
      mode: "opencode_cli",
      unavailable_reason: opencodeAvailable
        ? null
        : "未在本机检测到 opencode 可执行文件，无法通过官方 CLI 导入",
    },
  ];
}

function samplePreview(overrides: Partial<SessionCarryPreviewDto> = {}): SessionCarryPreviewDto {
  return {
    source: "claude",
    source_session_id: "claude-s1",
    target: "codex",
    target_mode: "pure_file",
    title: "修复构建失败",
    cwd: "/work/app",
    target_root: "/home/dev/.codex/sessions",
    stats: {
      message_count: 3,
      user_message_count: 1,
      assistant_message_count: 2,
      shell_call_count: 1,
      tool_note_count: 2,
      image_count: 1,
      truncated_tool_results: 1,
      dropped_thinking_count: 2,
    },
    already_carried_session_id: null,
    source_fingerprint: "fp-sha256-001",
    warnings: ["1 条超长工具输出已截断至 64 KiB"],
    ...overrides,
  };
}

function sampleResult(overrides: Partial<SessionCarryResultDto> = {}): SessionCarryResultDto {
  return {
    source: "claude",
    source_session_id: "claude-s1",
    target: "codex",
    target_mode: "pure_file",
    target_session_id: "codex-new-99",
    target_path: "/home/dev/.codex/sessions/2026/10/03/rollout-codex-new-99.jsonl",
    cwd: "/work/app",
    cached: false,
    stats: samplePreview().stats,
    resume: {
      command: "cd /work/app && codex resume codex-new-99",
      unavailable_reason: null,
      codex_provider: null,
      wsl_distro: null,
    },
    ...overrides,
  };
}

describe("SessionCarryDialog & SessionCarryControl", () => {
  beforeEach(() => {
    writeTextMock.mockReset().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: writeTextMock },
    });
  });

  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
    window.localStorage.clear();
    setActiveLocale("zh-CN");
  });

  it("loads targets, shows preview stats and unavailable OpenCode reason, confirms once, and reuses copy + terminal launch", async () => {
    let resolveExecute!: (value: SessionCarryResultDto) => void;
    const executePromise = new Promise<SessionCarryResultDto>((resolve) => {
      resolveExecute = resolve;
    });

    invokeMock.mockImplementation((cmd, args) => {
      if (cmd === "list_session_carry_targets") {
        return Promise.resolve(sampleTargets(false));
      }
      if (cmd === "preview_session_carry") {
        const target = typeof args?.target === "string" ? args.target : "codex";
        return Promise.resolve(samplePreview({ target }));
      }
      if (cmd === "execute_session_carry") {
        return executePromise;
      }
      if (cmd === "open_session_in_terminal") {
        return Promise.resolve({
          terminal_id: "iterm2",
          terminal_name: "iTerm2",
          command: "cd /work/app && codex resume codex-new-99",
          manual_paste_required: false,
        } satisfies OpenTerminalResultDto);
      }
      return Promise.reject(new Error(`unexpected invoke: ${cmd}`));
    });

    const onClose = vi.fn();
    render(
      <I18nProvider>
        <SessionCarryDialog source="claude" sessionId="claude-s1" onClose={onClose} />
      </I18nProvider>,
    );

    // Preview loads automatically for the first available target (Codex)
    expect(await screen.findByText("/home/dev/.codex/sessions")).toBeTruthy();
    expect(screen.getByText("1 条超长工具输出已截断至 64 KiB")).toBeTruthy();

    // Unavailable OpenCode target is disabled and exposes reason
    const opencodeBtn = screen.getByRole("button", { name: /OpenCode/ });
    expect((opencodeBtn as HTMLButtonElement).disabled).toBe(true);
    expect(
      screen.getByText("未在本机检测到 opencode 可执行文件，无法通过官方 CLI 导入"),
    ).toBeTruthy();

    // Double-clicking Confirm only invokes execute_session_carry once while in flight
    const confirmBtn = screen.getByRole("button", { name: "确认流转" });
    fireEvent.click(confirmBtn);
    fireEvent.click(confirmBtn);

    await waitFor(() => {
      const execCalls = invokeMock.mock.calls.filter(([cmd]) => cmd === "execute_session_carry");
      expect(execCalls).toHaveLength(1);
      expect(execCalls[0]?.[1]).toEqual({
        source: "claude",
        sessionId: "claude-s1",
        target: "codex",
        expectedSourceFingerprint: "fp-sha256-001",
      });
    });

    resolveExecute(sampleResult());

    // Completed view renders new session ID and SessionResumeCommand
    expect(await screen.findByText("codex-new-99")).toBeTruthy();
    expect(screen.getByText("cd /work/app && codex resume codex-new-99")).toBeTruthy();

    // Copy resume command reuses #522 SessionResumeCommand
    fireEvent.click(screen.getByRole("button", { name: "复制恢复命令" }));
    await waitFor(() => {
      expect(writeTextMock).toHaveBeenCalledWith("cd /work/app && codex resume codex-new-99");
    });

    // Open in preferred terminal reuses #522 open_session_in_terminal
    fireEvent.click(screen.getByRole("button", { name: "在终端中打开" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("open_session_in_terminal", {
        source: "codex",
        sessionId: "codex-new-99",
        cwd: "/work/app",
      });
    });
    expect(await screen.findByText("已在 iTerm2 中打开")).toBeTruthy();
  });

  it("requires explicit confirmation for OpenCode CLI target and displays cached reuse badge", async () => {
    invokeMock.mockImplementation((cmd, args) => {
      if (cmd === "list_session_carry_targets") {
        return Promise.resolve(sampleTargets(true));
      }
      if (cmd === "preview_session_carry") {
        if (args?.target === "opencode") {
          return Promise.resolve(
            samplePreview({
              target: "opencode",
              target_mode: "opencode_cli",
              target_root: null,
              already_carried_session_id: null,
              warnings: [],
            }),
          );
        }
        return Promise.resolve(
          samplePreview({
            target: "codex",
            already_carried_session_id: "codex-cached-77",
            warnings: [],
          }),
        );
      }
      if (cmd === "execute_session_carry") {
        const target = typeof args?.target === "string" ? args.target : "opencode";
        return Promise.resolve(
          sampleResult({
            target,
            target_mode: target === "opencode" ? "opencode_cli" : "pure_file",
            target_session_id: target === "opencode" ? "ses_oc_imported_88" : "codex-cached-77",
            target_path: target === "opencode" ? null : "/home/dev/.codex/cached.jsonl",
            cached: target !== "opencode",
            resume: {
              command:
                target === "opencode"
                  ? "cd /work/app && opencode --session ses_oc_imported_88"
                  : "cd /work/app && codex resume codex-cached-77",
            },
          }),
        );
      }
      return Promise.reject(new Error(`unexpected invoke: ${cmd}`));
    });

    render(
      <I18nProvider>
        <SessionCarryDialog source="claude" sessionId="claude-s1" onClose={vi.fn()} />
      </I18nProvider>,
    );

    // Initial Codex preview shows cached reuse hint and Reuse button label
    expect(
      await screen.findByText(
        "源文件未变化，将直接复用已流转会话 codex-cached-77，不重复创建文件。",
      ),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "复用已流转会话" })).toBeTruthy();

    // Switching to OpenCode previews CLI mode without executing yet
    fireEvent.click(screen.getByRole("button", { name: /OpenCode/ }));
    expect(
      await screen.findByText("通过官方 opencode session import 导入（不直写 SQLite）"),
    ).toBeTruthy();
    expect(
      invokeMock.mock.calls.filter(([cmd]) => cmd === "execute_session_carry"),
    ).toHaveLength(0);

    fireEvent.click(screen.getByRole("button", { name: "确认通过 OpenCode CLI 导入" }));
    expect(await screen.findByText("ses_oc_imported_88")).toBeTruthy();
    expect(
      screen.getByText("cd /work/app && opencode --session ses_oc_imported_88"),
    ).toBeTruthy();

    // Switch back to pick another tool and confirm cached Codex target
    fireEvent.click(screen.getByRole("button", { name: "流转到其他工具" }));
    fireEvent.click(await screen.findByRole("button", { name: /Codex/ }));
    fireEvent.click(await screen.findByRole("button", { name: "复用已流转会话" }));
    expect(await screen.findByText("已命中防重缓存")).toBeTruthy();
  });

  it("surfaces execution errors in alert role without crashing", async () => {
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "list_session_carry_targets") {
        return Promise.resolve(sampleTargets(false));
      }
      if (cmd === "preview_session_carry") {
        return Promise.resolve(samplePreview());
      }
      if (cmd === "execute_session_carry") {
        return Promise.reject(new Error("源会话文件在预览后已变化，请重新预览后再流转"));
      }
      return Promise.reject(new Error(`unexpected invoke: ${cmd}`));
    });

    render(
      <I18nProvider>
        <SessionCarryDialog source="claude" sessionId="claude-s1" onClose={vi.fn()} />
      </I18nProvider>,
    );

    expect(await screen.findByText("/home/dev/.codex/sessions")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "确认流转" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("源会话文件在预览后已变化");
  });

  it("gates SessionCarryControl visibility by supported source and file availability", async () => {
    invokeMock.mockResolvedValue([]);

    const { rerender } = render(
      <I18nProvider>
        <SessionCarryControl source="cursor_agent" sessionId="c1" fileAvailable />
      </I18nProvider>,
    );
    expect(screen.queryByRole("button", { name: "在其他工具中继续" })).toBeNull();

    rerender(
      <I18nProvider>
        <SessionCarryControl source="qoder_cn" sessionId="q1" fileAvailable={false} />
      </I18nProvider>,
    );
    const disabledBtn = screen.getByRole("button", { name: "在其他工具中继续" });
    expect((disabledBtn as HTMLButtonElement).disabled).toBe(true);

    rerender(
      <I18nProvider>
        <SessionCarryControl source="qoder" sessionId="q2" fileAvailable />
      </I18nProvider>,
    );
    const activeBtn = screen.getByRole("button", { name: "在其他工具中继续" });
    expect((activeBtn as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(activeBtn);
    expect(await screen.findByRole("dialog")).toBeTruthy();
  });
});
