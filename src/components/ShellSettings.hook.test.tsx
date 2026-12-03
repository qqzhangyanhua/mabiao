import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nProvider } from "../i18n";
import { setActiveLocale } from "../i18n/runtime";
import { ShellSettings } from "./ShellSettings";

const invokeMock = vi.hoisted(() =>
  vi.fn<(cmd: string, args?: Record<string, unknown>) => Promise<unknown>>(),
);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => invokeMock(cmd, args),
}));

function renderShell() {
  return render(
    <I18nProvider>
      <ShellSettings />
    </I18nProvider>,
  );
}

describe("ShellSettings", () => {
  afterEach(() => {
    cleanup();
    invokeMock.mockReset();
    window.localStorage.clear();
    setActiveLocale("zh-CN");
  });

  it("reads and writes launch and update preferences in both locales", async () => {
    invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_shell_prefs") {
        return Promise.resolve({ autostart: false, check_updates: false });
      }
      if (cmd === "set_shell_prefs") {
        return Promise.resolve(args?.prefs);
      }
      if (cmd === "check_for_update") {
        return Promise.resolve({ current: "0.1.7", latest: "0.1.8", update_available: true });
      }
      return Promise.reject(new Error(cmd));
    });

    window.localStorage.setItem("mabiao:locale", "zh-CN");
    renderShell();
    const autostart = await screen.findByRole("switch", { name: "开机自启" });
    await waitFor(() => {
      expect(autostart.hasAttribute("disabled")).toBe(false);
    });
    expect(autostart.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(autostart);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("set_shell_prefs", {
        prefs: { autostart: true, check_updates: false },
      });
    });

    cleanup();
    invokeMock.mockClear();
    window.localStorage.setItem("mabiao:locale", "en");
    renderShell();
    const updates = await screen.findByRole("switch", { name: "Check for updates" });
    await waitFor(() => {
      expect(updates.hasAttribute("disabled")).toBe(false);
    });
    fireEvent.click(updates);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("set_shell_prefs", {
        prefs: { autostart: false, check_updates: true },
      });
    });
    fireEvent.click(screen.getByRole("button", { name: "Check now" }));
    expect(await screen.findByText("Version 0.1.8 is available")).toBeTruthy();
  });
});
