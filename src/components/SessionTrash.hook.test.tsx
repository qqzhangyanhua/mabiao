import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { conversationSession } from "../lib/conversationHookTestSupport";
import type {
  ConversationPage,
  Filter,
  MoveSessionsToTrashResult,
  RestoreTrashedSessionResult,
  SessionTrashEligibility,
  SessionTrashListDto,
  SessionTrashPreviewDto,
  SessionTrashQuickSelectResult,
  TrashedSessionDto,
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

const DISABLED_SOURCE_REASONS: Record<string, string> = {
  cursor_agent: "Cursor Agent 属于只读数据库型来源，不支持移入回收站",
  opencode: "OpenCode 属于只读数据库型来源，不支持移入回收站",
  hermes: "Hermes 属于只读数据库型来源，不支持移入回收站",
  zed: "Zed 属于只读数据库型来源，不支持移入回收站",
};

function makeTrashEntry(overrides: Partial<TrashedSessionDto> = {}): TrashedSessionDto {
  return {
    entry_id: "20261206T090000Z-claude-low",
    source: "claude",
    session_id: "claude-low",
    trashed_at: "2026-12-06T09:00:00Z",
    status: "ready",
    planned_count: 1,
    total_bytes: 2048,
    total_tokens: 4200,
    project: "/workspace/demo",
    original_paths: ["/Users/demo/.claude/projects/demo/claude-low.jsonl"],
    items: [
      {
        original_path: "/Users/demo/.claude/projects/demo/claude-low.jsonl",
        kind: "file",
        byte_size: 2048,
        original_mtime: "2026-12-06T08:00:00Z",
      },
    ],
    ...overrides,
  };
}

describe("Conversations Session Trash workflow", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    window.location.hash = "";
  });

  afterEach(() => {
    cleanup();
  });

  it("supports multi-select, low-token quick select, disabled readonly/active rows, and preview-then-confirm move", async () => {
    const claudeLow = conversationSession("claude-low", {
      source: "claude",
      title: "Low token scratch",
      total_tokens: 4200,
    });
    const codexActive = conversationSession("codex-active", {
      source: "codex",
      title: "Active writing session",
      total_tokens: 3100,
    });
    const opencodeDb = conversationSession("oc-1", {
      source: "opencode",
      title: "OpenCode DB session",
      total_tokens: 1500,
    });

    let catalogRows = [claudeLow, codexActive, opencodeDb];
    let trashEntries: TrashedSessionDto[] = [];
    const calls: Array<{ cmd: string; args: Record<string, unknown> | undefined }> = [];

    invokeMock.mockImplementation((cmd, args) => {
      calls.push({ cmd, args: args as Record<string, unknown> | undefined });
      switch (cmd) {
        case "get_conversation_sessions_page":
          return Promise.resolve({
            rows: catalogRows,
            total: catalogRows.length,
          } satisfies ConversationPage);
        case "get_conversation_tool_names":
          return Promise.resolve([]);
        case "get_conversation_index_progress":
          return Promise.resolve({ indexed: 3, total: 3, index_bytes: 0 });
        case "list_session_trash":
          return Promise.resolve({
            entries: trashEntries,
            trash_root: "/app-data/session-trash",
            pure_file_sources: ["claude", "codex"],
            disabled_source_reasons: DISABLED_SOURCE_REASONS,
          } satisfies SessionTrashListDto);
        case "inspect_sessions_trash_eligibility":
          return Promise.resolve([
            { source: "claude", session_id: "claude-low", eligible: true },
            {
              source: "codex",
              session_id: "codex-active",
              eligible: false,
              skip_reason: "active_write",
              reason_text: "目标会话在最近 60 秒内仍有活跃写入",
            },
            {
              source: "opencode",
              session_id: "oc-1",
              eligible: false,
              skip_reason: "readonly_database",
              reason_text: DISABLED_SOURCE_REASONS.opencode,
            },
          ] satisfies SessionTrashEligibility[]);
        case "select_low_token_sessions_for_trash":
          return Promise.resolve({
            max_tokens: 10_000,
            eligible: [
              {
                source: "claude",
                session_id: "claude-low",
                title: "Low token scratch",
                project: "/workspace/demo",
                total_tokens: 4200,
                file_count: 1,
                total_bytes: 2048,
                target_paths: ["/Users/demo/.claude/projects/demo/claude-low.jsonl"],
              },
            ],
            skipped: {
              readonly_database: 1,
              no_standalone_files: 0,
              active_write: 1,
              locked: 0,
              file_unavailable: 0,
              shared_file: 0,
              other: 0,
            },
            truncated: false,
          } satisfies SessionTrashQuickSelectResult);
        case "preview_move_sessions_to_trash":
          return Promise.resolve({
            eligible: [
              {
                source: "claude",
                session_id: "claude-low",
                title: "Low token scratch",
                project: "/workspace/demo",
                total_tokens: 4200,
                file_count: 1,
                total_bytes: 2048,
                target_paths: ["/Users/demo/.claude/projects/demo/claude-low.jsonl"],
              },
            ],
            skipped: [],
            by_source: [{ source: "claude", count: 1, total_bytes: 2048 }],
            total_files: 1,
            total_bytes: 2048,
            total_tokens: 4200,
          } satisfies SessionTrashPreviewDto);
        case "move_sessions_to_trash": {
          const entry = makeTrashEntry();
          trashEntries = [entry];
          catalogRows = [codexActive, opencodeDb];
          return Promise.resolve({
            moved_count: 1,
            moved_files: 1,
            moved_bytes: 2048,
            archived_usage_records: 2,
            entries: [entry],
          } satisfies MoveSessionsToTrashResult);
        }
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

    await screen.findByText("Low token scratch");

    // 1. 进入多选批量清理模式，核对四个低 Token 档位按钮全部就绪
    fireEvent.click(screen.getByRole("button", { name: "批量清理" }));
    for (const label of ["<10k", "<20k", "<50k", "<100k"]) {
      expect(screen.getByRole("button", { name: label })).toBeTruthy();
    }

    // 2. 校验只读数据库型来源与 60 秒内活跃写入行禁用且给出清晰说明
    const opencodeCheckbox = await screen.findByLabelText("选择会话：OpenCode DB session");
    expect((opencodeCheckbox as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByText(DISABLED_SOURCE_REASONS.opencode)).toBeTruthy();

    await waitFor(() => {
      const activeCheckbox = screen.getByLabelText("选择会话：Active writing session");
      expect((activeCheckbox as HTMLInputElement).disabled).toBe(true);
    });
    expect(screen.getByText(/60 秒内仍有活跃写入/)).toBeTruthy();

    // 3. 点击 <10k 快速选中，自动跳过活跃写入与只读数据库来源
    fireEvent.click(screen.getByRole("button", { name: "<10k" }));
    await waitFor(() => {
      expect(screen.getByText("已选 1 场")).toBeTruthy();
    });
    expect(screen.getByText(/1 场 60 秒内活跃写入/)).toBeTruthy();
    expect(screen.getByText(/1 场只读数据库来源/)).toBeTruthy();
    expect(calls.some((c) => c.cmd === "select_low_token_sessions_for_trash")).toBe(true);

    // 4. 打开预览确认弹窗：只调 preview，不调 move
    fireEvent.click(screen.getByRole("button", { name: "预览并移入回收站" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("预览移入回收站")).toBeTruthy();
    expect(within(dialog).getByText(/历史消耗记录将按归档语义完整保留/)).toBeTruthy();
    expect(calls.some((c) => c.cmd === "move_sessions_to_trash")).toBe(false);

    // 5. 确认移入回收站：执行 move，更新回收站计数徽标并通知外部刷新
    fireEvent.click(within(dialog).getByRole("button", { name: "确认移入回收站（1 场）" }));
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });
    expect(calls.some((c) => c.cmd === "move_sessions_to_trash")).toBe(true);
    expect(onSessionsMutated).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      const trashButton = screen.getByRole("button", { name: /回收站/ });
      expect(within(trashButton).getByText("1")).toBeTruthy();
    });
  });

  it("shows original paths and trashed time in Trash view, only allows restore and open folder, and never offers permanent delete", async () => {
    const entry = makeTrashEntry();
    let trashEntries: TrashedSessionDto[] = [entry];
    const calls: Array<{ cmd: string; args: Record<string, unknown> | undefined }> = [];

    invokeMock.mockImplementation((cmd, args) => {
      calls.push({ cmd, args: args as Record<string, unknown> | undefined });
      switch (cmd) {
        case "get_conversation_sessions_page":
          return Promise.resolve({ rows: [], total: 0 } satisfies ConversationPage);
        case "get_conversation_tool_names":
          return Promise.resolve([]);
        case "get_conversation_index_progress":
          return Promise.resolve({ indexed: 0, total: 0, index_bytes: 0 });
        case "list_session_trash":
          return Promise.resolve({
            entries: trashEntries,
            trash_root: "/app-data/session-trash",
            pure_file_sources: ["claude"],
            disabled_source_reasons: DISABLED_SOURCE_REASONS,
          } satisfies SessionTrashListDto);
        case "open_session_trash_dir":
          return Promise.resolve(undefined);
        case "restore_session_from_trash":
          trashEntries = [];
          return Promise.resolve({
            source: "claude",
            session_id: "claude-low",
            restored_paths: entry.original_paths,
            records_written: 2,
          } satisfies RestoreTrashedSessionResult);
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

    // 入口带计数徽标
    const trashBtn = await waitFor(() => {
      const btn = screen.getByRole("button", { name: /回收站/ });
      expect(within(btn).getByText("1")).toBeTruthy();
      return btn;
    });
    fireEvent.click(trashBtn);

    // 回收站视图展示原路径、移入时间、一键恢复与在文件管理器中打开
    await screen.findByText("会话回收站");
    expect(screen.getByText("/Users/demo/.claude/projects/demo/claude-low.jsonl")).toBeTruthy();
    expect(screen.getByRole("button", { name: "一键恢复" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "在文件管理器中打开回收站目录" })).toBeTruthy();

    // 严禁任何应用内永久删除 / 清空回收站按钮
    for (const button of screen.getAllByRole("button")) {
      expect(button.textContent ?? "").not.toMatch(/永久删除|彻底删除|清空回收站|删除/);
    }

    // 打开系统文件管理器入口
    fireEvent.click(screen.getByRole("button", { name: "在文件管理器中打开回收站目录" }));
    await waitFor(() => {
      expect(calls.some((c) => c.cmd === "open_session_trash_dir")).toBe(true);
    });

    // 一键恢复
    fireEvent.click(screen.getByRole("button", { name: "一键恢复" }));
    await waitFor(() => {
      expect(
        calls.some(
          (c) =>
            c.cmd === "restore_session_from_trash" &&
            c.args?.source === "claude" &&
            c.args?.entryId === "20261206T090000Z-claude-low",
        ),
      ).toBe(true);
    });
    expect(onSessionsMutated).toHaveBeenCalledTimes(1);
    await screen.findByText("回收站为空");
  });

  it("shows skipped items in preview and keeps dialog open with alert when confirm re-validation fails", async () => {
    const claudeOk = conversationSession("c-ok", {
      source: "claude",
      title: "Ready to trash",
      total_tokens: 1800,
    });

    invokeMock.mockImplementation((cmd) => {
      switch (cmd) {
        case "get_conversation_sessions_page":
          return Promise.resolve({ rows: [claudeOk], total: 1 } satisfies ConversationPage);
        case "get_conversation_tool_names":
          return Promise.resolve([]);
        case "get_conversation_index_progress":
          return Promise.resolve({ indexed: 1, total: 1, index_bytes: 0 });
        case "list_session_trash":
          return Promise.resolve({
            entries: [],
            trash_root: "/app-data/session-trash",
            pure_file_sources: ["claude"],
            disabled_source_reasons: DISABLED_SOURCE_REASONS,
          } satisfies SessionTrashListDto);
        case "inspect_sessions_trash_eligibility":
          return Promise.resolve([{ source: "claude", session_id: "c-ok", eligible: true }]);
        case "preview_move_sessions_to_trash":
          return Promise.resolve({
            eligible: [
              {
                source: "claude",
                session_id: "c-ok",
                title: "Ready to trash",
                project: "/workspace/demo",
                total_tokens: 1800,
                file_count: 1,
                total_bytes: 1024,
                target_paths: ["/Users/demo/.claude/projects/demo/c-ok.jsonl"],
              },
            ],
            skipped: [
              {
                source: "codex",
                session_id: "x-locked",
                title: "Locked session",
                reason: "locked",
                reason_text: "检测到 Codex 写锁，会话正在写入中，已拒绝操作",
              },
            ],
            by_source: [{ source: "claude", count: 1, total_bytes: 1024 }],
            total_files: 1,
            total_bytes: 1024,
            total_tokens: 1800,
          } satisfies SessionTrashPreviewDto);
        case "move_sessions_to_trash":
          return Promise.reject(new Error("目标会话在最近 60 秒内仍有活跃写入，已拒绝操作"));
        default:
          return Promise.reject(new Error(`unexpected invoke: ${cmd}`));
      }
    });

    render(<Conversations filter={EMPTY_FILTER} revision={1} />);
    await screen.findByText("Ready to trash");

    fireEvent.click(screen.getByRole("button", { name: "批量清理" }));
    const checkbox = await screen.findByLabelText("选择会话：Ready to trash");
    fireEvent.click(checkbox);
    expect(screen.getByText("已选 1 场")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "预览并移入回收站" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText("已自动跳过，不会移动（1）")).toBeTruthy();
    expect(within(dialog).getByText(/检测到 Codex 写锁/)).toBeTruthy();

    fireEvent.click(within(dialog).getByRole("button", { name: "确认移入回收站（1 场）" }));
    await waitFor(() => {
      expect(within(dialog).getByRole("alert").textContent).toContain("60 秒内仍有活跃写入");
    });
    expect(screen.getByRole("dialog")).toBeTruthy();
  });
});
