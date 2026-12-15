import { cleanup, fireEvent, render, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { isMacPlatform, primaryModifierLabel, useKeyboardShortcuts } from "./useKeyboardShortcuts";

describe("useKeyboardShortcuts", () => {
  afterEach(() => {
    cleanup();
  });

  it("detects macOS platforms and formats the primary modifier label", () => {
    expect(isMacPlatform("MacIntel")).toBe(true);
    expect(isMacPlatform("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)")).toBe(true);
    expect(isMacPlatform("Win32")).toBe(false);
    expect(isMacPlatform("Linux x86_64")).toBe(false);
    expect(primaryModifierLabel(true)).toBe("⌘");
    expect(primaryModifierLabel(false)).toBe("Ctrl+");
  });

  it("triggers settings and command palette via Meta on macOS even when typing inside inputs", () => {
    const onNavigate = vi.fn();
    const onOpenSettings = vi.fn();
    const onToggleCommandPalette = vi.fn();
    const onRefresh = vi.fn();
    const onClearFilters = vi.fn();

    renderHook(() =>
      useKeyboardShortcuts({
        onNavigate,
        onOpenSettings,
        onToggleCommandPalette,
        onRefresh,
        onClearFilters,
        isMac: true,
      }),
    );

    const { container } = render(
      <div>
        <input aria-label="search" />
        <textarea aria-label="notes" />
        <select aria-label="picker">
          <option value="a">A</option>
        </select>
        <div contentEditable suppressContentEditableWarning data-testid="editable">
          edit
        </div>
      </div>,
    );

    const targets = [
      container.querySelector("input")!,
      container.querySelector("textarea")!,
      container.querySelector("select")!,
      container.querySelector('[data-testid="editable"]')!,
    ];

    for (const target of targets) {
      const commaEvent = new KeyboardEvent("keydown", {
        key: ",",
        metaKey: true,
        bubbles: true,
        cancelable: true,
      });
      target.dispatchEvent(commaEvent);
      expect(commaEvent.defaultPrevented).toBe(true);

      const kEvent = new KeyboardEvent("keydown", {
        key: "k",
        metaKey: true,
        bubbles: true,
        cancelable: true,
      });
      target.dispatchEvent(kEvent);
      expect(kEvent.defaultPrevented).toBe(true);
    }

    expect(onOpenSettings).toHaveBeenCalledTimes(targets.length);
    expect(onToggleCommandPalette).toHaveBeenCalledTimes(targets.length);

    // Ctrl+, and Ctrl+K do not trigger on macOS; Alt/Shift combos are also ignored
    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    fireEvent.keyDown(window, { key: ",", metaKey: true, altKey: true });
    fireEvent.keyDown(window, { key: "k", metaKey: true, shiftKey: true });
    expect(onOpenSettings).toHaveBeenCalledTimes(targets.length);
    expect(onToggleCommandPalette).toHaveBeenCalledTimes(targets.length);
  });

  it("triggers settings and command palette via Ctrl on Windows/Linux even inside inputs", () => {
    const onNavigate = vi.fn();
    const onToggleCommandPalette = vi.fn();

    renderHook(() =>
      useKeyboardShortcuts({
        onNavigate,
        onToggleCommandPalette,
        onRefresh: vi.fn(),
        onClearFilters: vi.fn(),
        isMac: false,
      }),
    );

    const { getByLabelText } = render(<input aria-label="filter" />);
    const input = getByLabelText("filter");

    const commaEvent = new KeyboardEvent("keydown", {
      key: ",",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    input.dispatchEvent(commaEvent);
    expect(commaEvent.defaultPrevented).toBe(true);
    expect(onNavigate).toHaveBeenCalledWith("settings");

    const kEvent = new KeyboardEvent("keydown", {
      key: "K",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    input.dispatchEvent(kEvent);
    expect(kEvent.defaultPrevented).toBe(true);
    expect(onToggleCommandPalette).toHaveBeenCalledTimes(1);

    // Meta does not trigger on non-macOS
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    fireEvent.keyDown(window, { key: "k", metaKey: true });
    expect(onNavigate).toHaveBeenCalledTimes(1);
    expect(onToggleCommandPalette).toHaveBeenCalledTimes(1);
  });

  it("preserves unmodified 1-0, R, and Escape shortcuts and keeps them disabled in typing targets", () => {
    const onNavigate = vi.fn();
    const onRefresh = vi.fn();
    const onClearFilters = vi.fn();

    renderHook(() =>
      useKeyboardShortcuts({
        onNavigate,
        onRefresh,
        onClearFilters,
        onToggleCommandPalette: vi.fn(),
        isMac: true,
      }),
    );

    fireEvent.keyDown(window, { key: "1" });
    fireEvent.keyDown(window, { key: "7" });
    fireEvent.keyDown(window, { key: "8" });
    fireEvent.keyDown(window, { key: "9" });
    fireEvent.keyDown(window, { key: "0" });
    fireEvent.keyDown(window, { key: "r" });
    fireEvent.keyDown(window, { key: "R" });
    fireEvent.keyDown(window, { key: "Escape" });

    expect(onNavigate).toHaveBeenNthCalledWith(1, "overview");
    expect(onNavigate).toHaveBeenNthCalledWith(2, "worktime");
    expect(onNavigate).toHaveBeenNthCalledWith(3, "report");
    expect(onNavigate).toHaveBeenNthCalledWith(4, "conversations");
    expect(onNavigate).toHaveBeenNthCalledWith(5, "work-notes");
    expect(onRefresh).toHaveBeenCalledTimes(2);
    expect(onClearFilters).toHaveBeenCalledTimes(1);

    // Typing inside an input suppresses 1-0, R, Escape
    const { getByLabelText } = render(<input aria-label="typing" />);
    const input = getByLabelText("typing");
    fireEvent.keyDown(input, { key: "2" });
    fireEvent.keyDown(input, { key: "r" });
    fireEvent.keyDown(input, { key: "Escape" });

    expect(onNavigate).toHaveBeenCalledTimes(5);
    expect(onRefresh).toHaveBeenCalledTimes(2);
    expect(onClearFilters).toHaveBeenCalledTimes(1);

    // Pre-consumed digit keys (e.g. Story Deck card jumping) do not switch views
    const consumedDigit = new KeyboardEvent("keydown", {
      key: "1",
      bubbles: true,
      cancelable: true,
    });
    consumedDigit.preventDefault();
    window.dispatchEvent(consumedDigit);
    expect(onNavigate).toHaveBeenCalledTimes(5);
  });
});
