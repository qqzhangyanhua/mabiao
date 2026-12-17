import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../i18n";
import { setActiveLocale } from "../i18n/runtime";
import type { OpenTerminalResultDto, SessionResumeDto } from "../types";
import { SessionResumeCommand } from "./SessionResumeCommand";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

const writeTextMock = vi.fn<(text: string) => Promise<void>>();

describe("SessionResumeCommand", () => {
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

  it("copies backend-resolved Codex override command and opens in terminal with matching params", async () => {
    const resume: SessionResumeDto = {
      command: "cd /work/app && codex -c model_provider=openai resume codex-1",
      codex_provider: {
        status: "overridden",
        rollout_provider: "openai",
        current_provider: "relay-x",
      },
    };
    invokeMock.mockResolvedValueOnce({
      terminal_id: "iterm2",
      terminal_name: "iTerm2",
      command: resume.command!,
      manual_paste_required: false,
      codex_provider: resume.codex_provider,
    } satisfies OpenTerminalResultDto);

    render(
      <I18nProvider>
        <SessionResumeCommand
          source="codex"
          sessionId="codex-1"
          cwd="/work/app"
          resume={resume}
        />
      </I18nProvider>,
    );

    expect(
      screen.getByText("cd /work/app && codex -c model_provider=openai resume codex-1"),
    ).toBeTruthy();
    expect(
      screen.getByText("已自动附加 -c model_provider=openai（当前默认供应商：relay-x）"),
    ).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "复制恢复命令" }));
    await waitFor(() => {
      expect(writeTextMock).toHaveBeenCalledWith(resume.command);
    });

    fireEvent.click(screen.getByRole("button", { name: "在终端中打开" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("open_session_in_terminal", {
        source: "codex",
        sessionId: "codex-1",
        cwd: "/work/app",
      });
    });
    expect(await screen.findByText("已在 iTerm2 中打开")).toBeTruthy();
  });

  it("handles Warp manual paste fallback, unavailable Codex provider warning, and launch errors", async () => {
    const resume: SessionResumeDto = {
      command: "cd /work/app && codex resume codex-old",
      codex_provider: {
        status: "unavailable",
        rollout_provider: "removed-relay",
        current_provider: "openai",
      },
    };
    invokeMock.mockResolvedValueOnce({
      terminal_id: "warp",
      terminal_name: "Warp",
      command: resume.command!,
      manual_paste_required: true,
      codex_provider: resume.codex_provider,
    } satisfies OpenTerminalResultDto);

    render(
      <I18nProvider>
        <SessionResumeCommand
          source="codex"
          sessionId="codex-old"
          cwd="/work/app"
          resume={resume}
        />
      </I18nProvider>,
    );

    expect(
      screen.getByText(
        "该会话原供应商为 removed-relay，当前默认为 openai 且原供应商未在 Codex 配置中启用，恢复可能触发供应商不匹配",
      ),
    ).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "在终端中打开" }));
    await waitFor(() => {
      expect(writeTextMock).toHaveBeenCalledWith(resume.command);
    });
    expect(
      await screen.findByText("已打开 Warp，恢复命令已复制到剪贴板，请直接粘贴执行"),
    ).toBeTruthy();

    // Error state surfaces alert
    invokeMock.mockRejectedValueOnce(new Error("首选终端 iTerm2 未在本机检测到"));
    fireEvent.click(screen.getByRole("button", { name: "在终端中打开" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
  });

  it("renders directory hint and backend-resolved workspace command for agy", async () => {
    const resume: SessionResumeDto = {
      command: "cd /work/AI && agy --conversation agy-1",
    };
    invokeMock.mockResolvedValueOnce({
      terminal_id: "terminal",
      terminal_name: "Terminal",
      command: resume.command!,
      manual_paste_required: false,
    } satisfies OpenTerminalResultDto);

    render(
      <I18nProvider>
        <SessionResumeCommand source="agy" sessionId="agy-1" cwd="AI" resume={resume} />
      </I18nProvider>,
    );

    expect(screen.getByText("在对应项目目录下执行，可直接粘贴或一键在终端打开")).toBeTruthy();
    expect(screen.getByText("cd /work/AI && agy --conversation agy-1")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "在终端中打开" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("open_session_in_terminal", {
        source: "agy",
        sessionId: "agy-1",
        cwd: "AI",
      });
    });
    expect(await screen.findByText("已在 Terminal 中打开")).toBeTruthy();
  });

  it("hides copy and open buttons when source has no public resume command", () => {
    render(
      <I18nProvider>
        <SessionResumeCommand source="dsh" sessionId="dsh-1" cwd="/work/app" />
      </I18nProvider>,
    );
    expect(screen.queryByRole("button", { name: "复制恢复命令" })).toBeNull();
    expect(screen.queryByRole("button", { name: "在终端中打开" })).toBeNull();
  });
});
