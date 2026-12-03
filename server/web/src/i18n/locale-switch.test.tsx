import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import { LOCALE_KEY } from "./locale";

afterEach(() => {
  cleanup();
  localStorage.setItem(LOCALE_KEY, "zh-CN");
});

describe("login locale switch", () => {
  it("switches copy and keeps the choice after reload", () => {
    render(<App />);
    expect(screen.getByLabelText("账号")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "English" }));
    expect(screen.getByLabelText("Account")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Sign in" })).toBeTruthy();
    expect(localStorage.getItem(LOCALE_KEY)).toBe("en");
    cleanup();
    render(<App />);
    expect(screen.getByLabelText("Account")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "中文" }));
    expect(screen.getByLabelText("账号")).toBeTruthy();
  });

  it("follows the browser when no preference is stored", () => {
    localStorage.removeItem(LOCALE_KEY);
    const original = Object.getOwnPropertyDescriptor(window.navigator, "language");
    Object.defineProperty(window.navigator, "language", { configurable: true, value: "fr-FR" });
    render(<App />);
    expect(screen.getByLabelText("Account")).toBeTruthy();
    cleanup();
    localStorage.removeItem(LOCALE_KEY);
    Object.defineProperty(window.navigator, "language", { configurable: true, value: "zh-CN" });
    render(<App />);
    expect(screen.getByLabelText("账号")).toBeTruthy();
    if (original) Object.defineProperty(window.navigator, "language", original);
  });
});
