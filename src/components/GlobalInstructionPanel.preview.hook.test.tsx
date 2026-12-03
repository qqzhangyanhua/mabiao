import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { GlobalInstructionDto, GlobalInstructionFile } from "../types";
import { GlobalInstructionPanel } from "./GlobalInstructionPanel";

const invokeMock = vi.fn<(cmd: string, args?: unknown) => Promise<unknown>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => invokeMock(cmd, args),
}));

afterEach(() => {
  cleanup();
  invokeMock.mockReset();
});

function file(overrides: Partial<GlobalInstructionFile> = {}): GlobalInstructionFile {
  return {
    kind: "file",
    display_path: "~/.codex/rules/style.md",
    abs_path: "/tmp/.codex/rules/style.md",
    byte_size: 12,
    modified_at: "2026-12-01T00:00:00Z",
    load_status: "loaded",
    evidence: "verified",
    content: "请保持向后兼容\n",
    error: null,
    note: null,
    action: null,
    editable: false,
    ...overrides,
  };
}

function snapshot(files: GlobalInstructionFile[]): GlobalInstructionDto {
  return {
    sources: [{ source: "codex", application: "Codex", files }],
    findings: [],
    selected_project: null,
    projects: [],
    hints: [],
    cross_tool: [
      {
        theme: "回答使用中文",
        present_in: ["Claude"],
        absent_in: ["Codex"],
      },
    ],
    investments: [],
    imbalances: [],
    claude_memories: [],
  };
}

describe("GlobalInstructionPanel preview", () => {
  it("shows the full body of a loaded file that cannot be edited", async () => {
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_global_instructions") {
        return Promise.resolve(snapshot([file()]));
      }
      return Promise.resolve([]);
    });
    render(<GlobalInstructionPanel />);
    fireEvent.click(await screen.findByRole("button", { name: /style\.md/ }));
    expect(screen.getByLabelText("~/.codex/rules/style.md 只读正文").textContent).toBe(
      "请保持向后兼容\n",
    );
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByText("「回答使用中文」")).toBeTruthy();
    expect(screen.getByText("出现在 Claude")).toBeTruthy();
    expect(screen.getByText("未出现在 Codex")).toBeTruthy();
  });

  it("previews a backup diff and rolls it back with the current mtime", async () => {
    const editable = file({
      display_path: "~/.claude/CLAUDE.md",
      abs_path: "/tmp/.claude/CLAUDE.md",
      content: "new line\n",
      editable: true,
    });
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_global_instructions") {
        return Promise.resolve(snapshot([editable]));
      }
      if (cmd === "list_global_instruction_backups") {
        return Promise.resolve([
          {
            id: "20261202T000000.000000000Z.bak",
            byte_size: 9,
            created_at: "2026-12-02T00:00:00Z",
          },
        ]);
      }
      if (cmd === "read_global_instruction_backup") {
        return Promise.resolve("old line\n");
      }
      if (cmd === "rollback_global_instruction") {
        return Promise.resolve({ modified_at: "2026-12-02T00:00:01Z", byte_size: 9 });
      }
      return Promise.resolve([]);
    });
    render(<GlobalInstructionPanel />);
    fireEvent.click(await screen.findByRole("button", { name: /CLAUDE\.md/ }));
    fireEvent.click(await screen.findByRole("button", { name: /选择备份/ }));
    fireEvent.click(await screen.findByRole("option", { name: /9 B/ }));
    const diff = await screen.findByLabelText("备份与当前正文的差异");
    expect(diff.textContent).toContain("old line");
    expect(diff.textContent).toContain("new line");
    fireEvent.click(screen.getByRole("button", { name: "回滚" }));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("rollback_global_instruction", {
        request: {
          abs_path: "/tmp/.claude/CLAUDE.md",
          backup_id: "20261202T000000.000000000Z.bak",
          expected_mtime: "2026-12-01T00:00:00Z",
        },
      });
    });
  });
});
