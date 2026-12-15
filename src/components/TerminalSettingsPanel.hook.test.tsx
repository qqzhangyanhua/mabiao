import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../i18n";
import { setActiveLocale } from "../i18n/runtime";
import type { TerminalPrefsView } from "../types";
import { TerminalSettingsPanel } from "./TerminalSettingsPanel";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: [string, Record<string, unknown>?]) => invokeMock(...args),
}));

function macView(preferred: string | null = null): TerminalPrefsView {
  return {
    platform: "macos",
    preferred_terminal: preferred,
    effective_terminal: preferred === "ghostty" ? null : (preferred ?? "terminal"),
    terminals: [
      { id: "terminal", label: "Terminal", available: true, detected_path: "/System/Applications/Utilities/Terminal.app" },
      { id: "iterm2", label: "iTerm2", available: true, detected_path: "/Applications/iTerm.app" },
      { id: "ghostty", label: "Ghostty", available: false },
      { id: "warp", label: "Warp", available: true, manual_paste_required: true },
    ],
  };
}

function renderPanel() {
  return render(
    <I18nProvider>
      <TerminalSettingsPanel />
    </I18nProvider>,
  );
}

describe("TerminalSettingsPanel", () => {
  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
    window.localStorage.clear();
    setActiveLocale("zh-CN");
  });

  it("loads detected terminals, saves preferred selection, and supports re-detect", async () => {
    let saved: string | null = null;
    invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_terminal_prefs") {
        return Promise.resolve(macView(saved));
      }
      if (cmd === "save_terminal_prefs") {
        saved = (args?.preferredTerminal as string | null) ?? null;
        return Promise.resolve(macView(saved));
      }
      return Promise.reject(new Error(`unexpected ${cmd}`));
    });

    window.localStorage.setItem("mabiao:locale", "zh-CN");
    renderPanel();

    expect(await screen.findByText("当前自动选择：Terminal")).toBeTruthy();
    expect(screen.getAllByText("已安装").length).toBeGreaterThanOrEqual(3);
    expect(screen.getByText("未安装")).toBeTruthy();
    expect(screen.getByText("打开目录并复制命令")).toBeTruthy();

    // Open Select and choose iTerm2
    const trigger = screen.getByRole("button", { name: /首选终端/ });
    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole("option", { name: "iTerm2" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_terminal_prefs", {
        preferredTerminal: "iterm2",
      });
    });
    expect(await screen.findByText("终端偏好已保存")).toBeTruthy();

    // Switch back to Auto -> persists null
    fireEvent.click(screen.getByRole("button", { name: /首选终端/ }));
    fireEvent.click(screen.getByRole("option", { name: "自动选择（优先已安装）" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("save_terminal_prefs", {
        preferredTerminal: null,
      });
    });

    // Re-detect calls get_terminal_prefs again once saving settles
    const redetect = screen.getByRole<HTMLButtonElement>("button", { name: "重新探测" });
    await waitFor(() => {
      expect(redetect.disabled).toBe(false);
    });
    invokeMock.mockClear();
    fireEvent.click(redetect);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("get_terminal_prefs");
    });
  });

  it("shows Windows WSL hint and surfaces backend save errors", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "get_terminal_prefs") {
        return Promise.resolve<TerminalPrefsView>({
          platform: "windows",
          preferred_terminal: "windows_terminal",
          effective_terminal: "windows_terminal",
          terminals: [
            { id: "windows_terminal", label: "Windows Terminal", available: true },
            { id: "powershell", label: "PowerShell", available: true },
            { id: "cmd", label: "Command Prompt (cmd)", available: true },
          ],
        });
      }
      if (cmd === "save_terminal_prefs") {
        return Promise.reject(new Error("保存失败：权限不足"));
      }
      return Promise.reject(new Error(cmd));
    });

    renderPanel();
    expect(
      await screen.findByText("Windows 会自动识别 WSL 会话并通过 wsl.exe 透传发行版与工作目录。"),
    ).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /首选终端/ }));
    fireEvent.click(screen.getByRole("option", { name: "PowerShell" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
  });

  it("renders translated copy in English locale", async () => {
    invokeMock.mockResolvedValueOnce(macView("iterm2"));
    window.localStorage.setItem("mabiao:locale", "en");
    renderPanel();
    expect(await screen.findByText("Session terminal")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Re-detect" })).toBeTruthy();
    expect(screen.getByText("Not installed")).toBeTruthy();
  });
});
