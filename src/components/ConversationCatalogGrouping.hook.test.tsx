import { invoke } from "@tauri-apps/api/core";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { conversationSession } from "../lib/conversationHookTestSupport";
import type { ConversationPage, Filter, SessionTrashListDto } from "../types";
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

describe("ConversationCatalog project grouping", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    window.location.hash = "";
  });

  afterEach(() => {
    cleanup();
  });

  it("defaults to list mode with zero regression, groups and folds noise in project mode, and auto-expands on search hits", async () => {
    const repoAlphaLatest = conversationSession("alpha-wt", {
      source: "claude",
      title: "Alpha worktree session",
      project: "/Users/alice/repos/alpha/.claude/worktrees/feat-x",
      canonical_project: "/Users/alice/repos/alpha",
      ended_at: "2026-12-06T11:00:00Z",
      total_tokens: 5000,
      branch_count: 2,
      subagent_count: 1,
    });
    const repoBetaOlder = conversationSession("beta-1", {
      source: "codex",
      title: "Beta older session",
      project: "/Users/alice/repos/beta",
      ended_at: "2026-12-05T09:00:00Z",
      total_tokens: 2500,
    });
    const draftSession = conversationSession("draft-1", {
      source: "codex",
      title: "Draft scratch note",
      project: "/Users/alice/scratch/quick-note",
      ended_at: "2026-12-06T12:00:00Z",
      total_tokens: 800,
    });
    const tmpNoise = conversationSession("tmp-1", {
      source: "claude",
      title: "Temp needle probe",
      project: "/tmp/probe-run",
      ended_at: "2026-12-06T12:30:00Z",
      total_tokens: 600,
    });
    const winTempNoise = conversationSession("win-tmp-1", {
      source: "codex",
      title: "Windows temp run",
      project: "C:\\Users\\alice\\AppData\\Local\\Temp\\sandbox",
      ended_at: "2026-12-06T12:10:00Z",
      total_tokens: 400,
    });
    const dotNoise = conversationSession("dot-1", {
      source: "claude",
      title: "Hidden home config",
      project: "/Users/alice/.claude",
      ended_at: "2026-12-06T12:20:00Z",
      total_tokens: 300,
    });
    const rootNoise = conversationSession("root-1", {
      source: "codex",
      title: "Root dir session",
      project: "/",
      ended_at: "2026-12-06T10:00:00Z",
      total_tokens: 200,
    });

    const allRows = [
      tmpNoise,
      dotNoise,
      winTempNoise,
      draftSession,
      repoAlphaLatest,
      rootNoise,
      repoBetaOlder,
    ];

    const pageQueries: Array<Record<string, unknown>> = [];
    invokeMock.mockImplementation((cmd, args) => {
      switch (cmd) {
        case "get_conversation_sessions_page": {
          const query = ((args as { query?: Record<string, unknown> } | undefined)?.query ?? {});
          pageQueries.push(query);
          const search = typeof query.search === "string" ? query.search.trim().toLowerCase() : "";
          const filtered = search
            ? allRows
                .filter(
                  (row) =>
                    row.title.toLowerCase().includes(search) ||
                    row.project.toLowerCase().includes(search),
                )
                .map((row) => ({ ...row, match_field: "title" as const }))
            : allRows;
          return Promise.resolve({
            rows: filtered,
            total: filtered.length,
          } satisfies ConversationPage);
        }
        case "get_conversation_tool_names":
          return Promise.resolve([]);
        case "get_conversation_index_progress":
          return Promise.resolve({ indexed: allRows.length, total: allRows.length, index_bytes: 0 });
        case "list_session_trash":
          return Promise.resolve({
            entries: [],
            trash_root: "/app-data/session-trash",
            pure_file_sources: ["claude", "codex"],
            disabled_source_reasons: {},
          } satisfies SessionTrashListDto);
        case "inspect_sessions_trash_eligibility":
          return Promise.resolve(
            allRows.map((row) => ({
              source: row.source,
              session_id: row.session_id,
              eligible: true,
            })),
          );
        default:
          return Promise.reject(new Error(`unexpected invoke: ${cmd}`));
      }
    });

    render(<Conversations filter={EMPTY_FILTER} revision={1} />);

    // 1. Default mode is flat list ("列表") with page_size=20 and zero regression
    await screen.findByText("Alpha worktree session");
    expect(screen.getByRole("radio", { name: "列表" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("radio", { name: "按项目分组" }).getAttribute("aria-checked")).toBe(
      "false",
    );
    expect(pageQueries[0]?.page_size).toBe(20);
    // All noise rows visible in default flat list, and #514 badges preserved
    expect(screen.getByText("Temp needle probe")).toBeTruthy();
    expect(screen.getByText("2 个分支")).toBeTruthy();
    expect(screen.getByText("1 个子代理")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /其他文件夹/ })).toBeNull();

    // 2. Switch to "按项目分组"
    fireEvent.click(screen.getByRole("radio", { name: "按项目分组" }));
    await waitFor(() => {
      expect(pageQueries.some((q) => q.page_size === 200)).toBe(true);
    });

    // Normal projects sorted by latest session desc: alpha before beta; draft separate; other at bottom
    const groupButtons = screen
      .getAllByRole("button")
      .filter((btn) => btn.hasAttribute("aria-expanded") && btn.classList.contains("conversation-project-group-toggle"));
    const groupTexts = groupButtons.map((btn) => btn.textContent ?? "");
    expect(groupTexts[0]).toContain("alpha");
    expect(groupTexts[1]).toContain("beta");
    expect(groupTexts[2]).toContain("草稿会话");
    expect(groupTexts[3]).toContain("其他文件夹");

    // "草稿会话" shows draft session; "其他文件夹" is collapsed by default so noise rows are hidden
    expect(screen.getByText("Draft scratch note")).toBeTruthy();
    expect(screen.getByText("Alpha worktree session")).toBeTruthy();
    expect(screen.getByText("2 个分支")).toBeTruthy();
    const otherToggle = screen.getByRole("button", { name: /其他文件夹/ });
    expect(otherToggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Temp needle probe")).toBeNull();
    expect(screen.queryByText("Windows temp run")).toBeNull();
    expect(screen.queryByText("Hidden home config")).toBeNull();
    expect(screen.queryByText("Root dir session")).toBeNull();

    // Manually expand and collapse "其他文件夹"
    fireEvent.click(otherToggle);
    expect(otherToggle.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("Temp needle probe")).toBeTruthy();
    expect(screen.getByText("Windows temp run")).toBeTruthy();
    expect(screen.getByText("Hidden home config")).toBeTruthy();
    expect(screen.getByText("Root dir session")).toBeTruthy();
    fireEvent.click(otherToggle);
    expect(otherToggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Temp needle probe")).toBeNull();

    // #529 multi-select works in grouped mode
    fireEvent.click(screen.getByRole("button", { name: "批量清理" }));
    const alphaCheckbox = await screen.findByLabelText("选择会话：Alpha worktree session");
    fireEvent.click(alphaCheckbox);
    expect(screen.getByText("已选 1 场")).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: "退出多选" })[0]);

    // Manually collapse normal project "alpha" to verify search auto-expands it too
    const alphaToggle = screen.getByRole("button", { name: /alpha/ });
    fireEvent.click(alphaToggle);
    expect(alphaToggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Alpha worktree session")).toBeNull();

    // 3. Search hitting a session inside collapsed "其他文件夹" auto-expands it
    const searchInput = screen.getByRole("searchbox", { name: "搜索对话记录" });
    fireEvent.change(searchInput, { target: { value: "needle" } });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 360));
    });
    await waitFor(() => {
      expect(screen.getByText("Temp needle probe")).toBeTruthy();
    });
    expect(screen.getByRole("button", { name: /其他文件夹/ }).getAttribute("aria-expanded")).toBe(
      "true",
    );

    // Search hitting manually collapsed project "alpha" auto-expands it
    fireEvent.change(searchInput, { target: { value: "worktree" } });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 360));
    });
    await waitFor(() => {
      expect(screen.getByText("Alpha worktree session")).toBeTruthy();
    });
    expect(screen.getByRole("button", { name: /alpha/ }).getAttribute("aria-expanded")).toBe("true");

    // Clearing search returns "其他文件夹" and manually collapsed "alpha" to collapsed
    fireEvent.change(searchInput, { target: { value: "" } });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 360));
    });
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /其他文件夹/ }).getAttribute("aria-expanded")).toBe(
        "false",
      );
    });
    expect(screen.getByRole("button", { name: /alpha/ }).getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("Temp needle probe")).toBeNull();
    expect(screen.queryByText("Alpha worktree session")).toBeNull();
  });
});
