import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { conversationSession } from "../lib/conversationHookTestSupport";
import type {
  ClaudeRelocatePreviewDto,
  ClaudeRelocateResultDto,
  ConversationPage,
  Filter,
  SessionTrashListDto,
} from "../types";
import { Conversations } from "./Conversations";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => undefined)),
}));

const invokeMock = vi.mocked(invoke);

const EMPTY_FILTER: Filter = {
  from: null,
  to: null,
  sources: [],
  models: [],
  providers: [],
  projects: [],
};

const VALID_TOKEN = "a".repeat(64);

function makePreview(overrides: Partial<ClaudeRelocatePreviewDto> = {}): ClaudeRelocatePreviewDto {
  return {
    source_project_path: "/workspace/old-app",
    target_project_path: "/workspace/new-app",
    source_storage_dir: "/Users/alice/.claude/projects/-workspace-old-app",
    target_storage_dir: "/Users/alice/.claude/projects/-workspace-new-app",
    affected_sessions: 3,
    file_count: 5,
    jsonl_file_count: 4,
    total_bytes: 12_288,
    usage_record_count: 28,
    archived_usage_record_count: 2,
    confirm_token: VALID_TOKEN,
    remote_server_configured: false,
    remote_fingerprint_warning: null,
    ...overrides,
  };
}

function makeResult(overrides: Partial<ClaudeRelocateResultDto> = {}): ClaudeRelocateResultDto {
  return {
    source_project_path: "/workspace/old-app",
    target_project_path: "/workspace/new-app",
    source_storage_dir: "/Users/alice/.claude/projects/-workspace-old-app",
    target_storage_dir: "/Users/alice/.claude/projects/-workspace-new-app",
    backup_dir: "/app-data/session-relocate-backups/claude/20261206T120000Z-workspace-old-app",
    affected_sessions: 3,
    file_count: 5,
    total_bytes: 12_288,
    rewritten_jsonl_files: 4,
    rewritten_index_file: true,
    table_counts: {
      ingested_files: 4,
      usage_records: 28,
      archived_usage_records: 2,
      conversation_sessions: 4,
      conversation_session_files: 4,
      conversation_files: 4,
      usage_rollup_rows: 10,
    },
    ...overrides,
  };
}

describe("Conversations Claude project relocation two-phase workflow", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    window.location.hash = "";
  });

  afterEach(() => {
    cleanup();
  });

  it("opens from project group menu for pure-file Claude project, previews with remote fingerprint warning, invalidates on edit, and confirms with SHA-256 token", async () => {
    const claudeRow = conversationSession("claude-1", {
      source: "claude",
      title: "Refactor auth",
      project: "/workspace/old-app",
      canonical_project: "/workspace/old-app",
      source_file: "/Users/alice/.claude/projects/-workspace-old-app/claude-1.jsonl",
      ended_at: "2026-12-06T10:00:00Z",
    });
    const codexRow = conversationSession("codex-1", {
      source: "codex",
      title: "Codex only project",
      project: "/workspace/codex-only",
      canonical_project: "/workspace/codex-only",
      ended_at: "2026-12-05T10:00:00Z",
    });

    let rows = [claudeRow, codexRow];
    const calls: Array<{ cmd: string; args: Record<string, unknown> | undefined }> = [];

    invokeMock.mockImplementation((cmd, args) => {
      calls.push({ cmd, args: args as Record<string, unknown> | undefined });
      switch (cmd) {
        case "get_conversation_sessions_page":
          return Promise.resolve({ rows, total: rows.length } satisfies ConversationPage);
        case "get_conversation_tool_names":
          return Promise.resolve([]);
        case "get_conversation_index_progress":
          return Promise.resolve({ indexed: rows.length, total: rows.length, index_bytes: 0 });
        case "list_session_trash":
          return Promise.resolve({
            entries: [],
            trash_root: "/app-data/session-trash",
            pure_file_sources: ["claude", "codex"],
            disabled_source_reasons: {},
          } satisfies SessionTrashListDto);
        case "preview_relocate_claude_project":
          return Promise.resolve(
            makePreview({
              remote_server_configured: true,
              remote_fingerprint_warning:
                "已配置远程服务：因推送指纹包含源文件路径，历史区间后续重推可能因路径变化产生新指纹（ADR 0026）。",
            }),
          );
        case "relocate_claude_project":
          rows = [
            {
              ...claudeRow,
              project: "/workspace/new-app",
              canonical_project: "/workspace/new-app",
              source_file: "/Users/alice/.claude/projects/-workspace-new-app/claude-1.jsonl",
            },
            codexRow,
          ];
          return Promise.resolve(makeResult());
        default:
          return Promise.reject(new Error(`unexpected invoke: ${cmd}`));
      }
    });

    const onSessionsMutated = vi.fn();
    render(
      <Conversations
        filter={EMPTY_FILTER}
        revision={1}
        onSessionsMutated={onSessionsMutated}
      />,
    );

    await screen.findByText("Refactor auth");
    // Switch to grouped view
    fireEvent.click(screen.getByRole("radio", { name: "按项目分组" }));

    // Only the Claude project group renders the project action menu button; Codex-only group does not
    const menuTriggers = await screen.findAllByRole("button", { name: "项目操作菜单" });
    expect(menuTriggers).toHaveLength(1);

    fireEvent.click(menuTriggers[0]);
    const menuItem = await screen.findByRole("menuitem", { name: "迁移项目会话" });
    fireEvent.click(menuItem);

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("迁移 Claude Code 项目会话")).toBeTruthy();

    // Confirm button not clickable before preview
    expect(
      within(dialog).getByRole<HTMLButtonElement>("button", { name: "确认迁移" }).disabled,
    ).toBe(true);

    const targetInput = within(dialog).getByLabelText("目标项目绝对路径");
    fireEvent.change(targetInput, { target: { value: "/workspace/new-app" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "预览迁移" }));

    await within(dialog).findByText(VALID_TOKEN);
    expect(within(dialog).getByText(/历史区间后续重推可能因路径变化产生新指纹/)).toBeTruthy();
    expect(within(dialog).getByText("3")).toBeTruthy();

    // Editing target path after preview must invalidate the previous preview and disable Confirm
    fireEvent.change(targetInput, { target: { value: "/workspace/edited-app" } });
    expect(within(dialog).queryByText(VALID_TOKEN)).toBeNull();
    expect(
      within(dialog).getByRole<HTMLButtonElement>("button", { name: "确认迁移" }).disabled,
    ).toBe(true);

    // Re-preview with final target and confirm
    fireEvent.change(targetInput, { target: { value: "/workspace/new-app" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "预览迁移" }));
    await within(dialog).findByText(VALID_TOKEN);

    fireEvent.click(within(dialog).getByRole("button", { name: "确认迁移" }));

    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    const relocateCall = calls.find((entry) => entry.cmd === "relocate_claude_project");
    expect(relocateCall?.args).toEqual({
      request: {
        source_project_path: "/workspace/old-app",
        target_project_path: "/workspace/new-app",
        source_storage_dir: "/Users/alice/.claude/projects/-workspace-old-app",
        confirm_token: VALID_TOKEN,
      },
    });
    expect(onSessionsMutated).toHaveBeenCalledTimes(1);
    await screen.findByText(/已迁移 Claude Code 项目会话/);
  });

  it("omits remote fingerprint warning when remote server is unconfigured and surfaces stale-token confirm errors cleanly", async () => {
    const claudeRow = conversationSession("claude-2", {
      source: "claude",
      title: "Local only",
      project: "/workspace/local-app",
      canonical_project: "/workspace/local-app",
      source_file: "/Users/alice/.claude/projects/-workspace-local-app/claude-2.jsonl",
    });

    invokeMock.mockImplementation((cmd) => {
      switch (cmd) {
        case "get_conversation_sessions_page":
          return Promise.resolve({ rows: [claudeRow], total: 1 } satisfies ConversationPage);
        case "get_conversation_tool_names":
          return Promise.resolve([]);
        case "get_conversation_index_progress":
          return Promise.resolve({ indexed: 1, total: 1, index_bytes: 0 });
        case "list_session_trash":
          return Promise.resolve({
            entries: [],
            trash_root: "/app-data/session-trash",
            pure_file_sources: ["claude"],
            disabled_source_reasons: {},
          } satisfies SessionTrashListDto);
        case "preview_relocate_claude_project":
          return Promise.resolve(
            makePreview({
              source_project_path: "/workspace/local-app",
              target_project_path: "/workspace/local-app-2",
              source_storage_dir: "/Users/alice/.claude/projects/-workspace-local-app",
              target_storage_dir: "/Users/alice/.claude/projects/-workspace-local-app-2",
              remote_server_configured: false,
              remote_fingerprint_warning: null,
            }),
          );
        case "relocate_claude_project":
          return Promise.reject(
            new Error("确认 Token 已失效或源会话文件在预览后发生变更，请重新预览后再迁移"),
          );
        default:
          return Promise.reject(new Error(`unexpected invoke: ${cmd}`));
      }
    });

    render(<Conversations filter={EMPTY_FILTER} revision={1} />);
    await screen.findByText("Local only");

    // Open from catalog toolbar entry in list mode
    fireEvent.click(screen.getByRole("button", { name: "迁移项目会话" }));
    const dialog = await screen.findByRole("dialog");

    fireEvent.change(within(dialog).getByLabelText("目标项目绝对路径"), {
      target: { value: "/workspace/local-app-2" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "预览迁移" }));

    await within(dialog).findByText(VALID_TOKEN);
    // Remote fingerprint warning must NOT appear when remote server is unconfigured
    expect(within(dialog).queryByText(/新指纹/)).toBeNull();

    // Confirm fails due to file change -> dialog remains open and shows error alert
    fireEvent.click(within(dialog).getByRole("button", { name: "确认迁移" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert.textContent).toContain("确认 Token 已失效");
  });
});
