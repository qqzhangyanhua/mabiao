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

function snapshot(
  files: GlobalInstructionFile[],
  patch: Partial<GlobalInstructionDto> = {},
): GlobalInstructionDto {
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
    ...patch,
  };
}

describe("GlobalInstructionPanel", () => {
  it("shows read-only file body on default tab and cross-tool diffs on analysis tab", async () => {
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

    fireEvent.click(screen.getByRole("tab", { name: /对比与用量/ }));
    expect(screen.getByText("「回答使用中文」")).toBeTruthy();
    expect(screen.getByText("Claude")).toBeTruthy();
    expect(screen.getByText("Codex")).toBeTruthy();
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
    expect(diff.textContent).toContain("- new line");
    expect(diff.textContent).toContain("+ old line");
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

  it("preserves drafts in other files when saving one file and confirms reload when dirty", async () => {
    const fileA = file({
      display_path: "~/.claude/CLAUDE.md",
      abs_path: "/tmp/.claude/CLAUDE.md",
      content: "alpha\n",
      editable: true,
    });
    const fileB = file({
      display_path: "~/.codex/AGENTS.md",
      abs_path: "/tmp/.codex/AGENTS.md",
      content: "beta\n",
      editable: true,
    });
    let savedAlpha = "alpha\n";
    invokeMock.mockImplementation((cmd, args) => {
      if (cmd === "get_global_instructions") {
        return Promise.resolve(
          snapshot([], {
            sources: [
              { source: "claude", application: "Claude", files: [{ ...fileA, content: savedAlpha }] },
              { source: "codex", application: "Codex", files: [fileB] },
            ],
          }),
        );
      }
      if (cmd === "write_global_instruction") {
        const req = (args as { request: { content: string } }).request;
        savedAlpha = req.content;
        return Promise.resolve({ modified_at: "2026-12-02T00:00:00Z", byte_size: savedAlpha.length });
      }
      return Promise.resolve([]);
    });

    render(<GlobalInstructionPanel />);
    fireEvent.click(await screen.findByRole("button", { name: /CLAUDE\.md/ }));
    fireEvent.change(screen.getByLabelText("编辑 ~/.claude/CLAUDE.md"), {
      target: { value: "alpha updated\n" },
    });

    fireEvent.click(screen.getByRole("button", { name: /AGENTS\.md/ }));
    fireEvent.change(screen.getByLabelText("编辑 ~/.codex/AGENTS.md"), {
      target: { value: "beta draft\n" },
    });

    // Save CLAUDE.md via Cmd+S
    fireEvent.click(screen.getByRole("button", { name: /CLAUDE\.md/ }));
    fireEvent.keyDown(screen.getByLabelText("编辑 ~/.claude/CLAUDE.md"), {
      key: "s",
      metaKey: true,
    });

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("write_global_instruction", {
        request: {
          abs_path: "/tmp/.claude/CLAUDE.md",
          content: "alpha updated\n",
          expected_mtime: "2026-12-01T00:00:00Z",
        },
      });
    });

    // AGENTS.md draft must still be preserved
    fireEvent.click(screen.getByRole("button", { name: /AGENTS\.md/ }));
    expect(screen.getByLabelText<HTMLTextAreaElement>("编辑 ~/.codex/AGENTS.md").value).toBe(
      "beta draft\n",
    );

    // Clicking reload prompts confirmation instead of silently wiping draft
    fireEvent.click(screen.getByRole("button", { name: "重新读取" }));
    expect(screen.getByText(/还有 1 份未保存修改/)).toBeTruthy();

    // Reverting text to original clears dirty state
    fireEvent.change(screen.getByLabelText("编辑 ~/.codex/AGENTS.md"), {
      target: { value: "beta\n" },
    });
    expect(screen.queryByText(/还有 1 份未保存修改/)).toBeNull();
  });

  it("jumps from a checkup finding directly to the offending file", async () => {
    const emptyFile = file({
      display_path: "~/.claude/CLAUDE.md",
      abs_path: "/tmp/.claude/CLAUDE.md",
      byte_size: 0,
      content: "",
      editable: true,
    });
    invokeMock.mockImplementation((cmd) => {
      if (cmd === "get_global_instructions") {
        return Promise.resolve(
          snapshot([], {
            sources: [{ source: "claude", application: "Claude", files: [emptyFile] }],
            findings: [
              {
                kind: "empty",
                severity: "high",
                source: "claude",
                application: "Claude",
                display_path: "~/.claude/CLAUDE.md",
                problem: "~/.claude/CLAUDE.md 存在但是 0 字节，等于没有写过内容。",
                consequence: "Claude 会把它当全局指令加载，但每次会话都读到空文本，偏好不会生效。",
              },
            ],
          }),
        );
      }
      return Promise.resolve([]);
    });

    render(<GlobalInstructionPanel />);
    fireEvent.click(await screen.findByRole("button", { name: "查看体检" }));
    fireEvent.click(await screen.findByRole("button", { name: "定位文件" }));
    expect(await screen.findByLabelText("编辑 ~/.claude/CLAUDE.md")).toBeTruthy();
  });
});
