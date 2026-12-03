import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ConversationContextManifest } from "../types";
import { ConversationContextManifestPanel } from "./ConversationContextManifest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));

const manifest: ConversationContextManifest = {
  items: [
    {
      layer: "on_disk_possible",
      kind: "skill",
      id: "user:deploy",
      label: "deploy",
      is_unused_install: true,
    },
  ],
  has_injected_snapshot: true,
  injected_note: "下列条目已注入本会话首轮上下文。",
};

describe("ConversationContextManifestPanel unused installs", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
    localStorage.clear();
  });

  it("shows disk-only installs in their own group and keeps them out of the collapsed summary", () => {
    render(
      <ConversationContextManifestPanel manifest={manifest} source="grok" sessionId="s1" />,
    );
    expect(screen.getByText(/可能生效 0/)).toBeTruthy();
    expect(screen.queryByText(/白装了/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    expect(screen.getByText("白装了 · 1")).toBeTruthy();
    expect(screen.getByText("deploy")).toBeTruthy();
  });
});
