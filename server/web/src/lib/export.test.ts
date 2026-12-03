import { describe, expect, it } from "vitest";
import type { AccountView, CoverageView, SummaryResponse } from "../api/types";
import type { SessionListItem } from "../api/types";
import { memberRows, sessionRows, sessionsAsJson, summaryRows, timelineRows, toMarkdown } from "./export";
import { formatDateTime } from "./format";

const row = (key: string, unified: number, snapshot: number) => ({
  key,
  label: key,
  id: null,
  record_count: 2,
  total_tokens: 3000,
  cost_snapshot: snapshot,
  unified_cost: unified,
  unpriced_count: 1,
  session_count: 0,
});

describe("summaryRows", () => {
  it("lists every dimension with both costs, whatever the page toggle says", () => {
    const summary: SummaryResponse = {
      totals: {
        record_count: 2,
        total_tokens: 3000,
        cost_snapshot_total: 9,
        unified_cost_total: 1,
        unified_unpriced_count: 1,
      },
      by_day: [row("2026-03-01", 1, 9)],
      by_account: [row("alice", 1, 9)],
      by_source: [row("codex", 1, 9)],
      by_model: [row("gpt-5", 1, 9)],
      by_project: [],
    };
    const rows = summaryRows(summary);
    expect(rows[0]).toEqual([
      "维度",
      "名称",
      "记录数",
      "会话数",
      "token",
      "统一价费用",
      "客户端快照费用",
      "统一价未定价记录数",
    ]);
    expect(rows.slice(1).map((r) => r[0])).toEqual(["按天", "按成员", "按 Agent 工具", "按模型"]);
    expect(rows[1]).toEqual(["按天", "2026-03-01", 2, 0, 3000, 1, 9, 1]);
    expect(summaryRows(summary, "zh-CN", "hour").slice(1).map((r) => r[0])).toEqual([
      "按小时",
      "按成员",
      "按 Agent 工具",
      "按模型",
    ]);
    expect(summaryRows(summary, "zh-CN", "week")[1]?.[0]).toBe("按周");
    expect(summaryRows(summary, "zh-CN", "month")[1]?.[0]).toBe("按月");
  });

  it("names an unmatched project from the catalog and leaves a real name", () => {
    const summary: SummaryResponse = {
      totals: {
        record_count: 2,
        total_tokens: 3000,
        cost_snapshot_total: 9,
        unified_cost_total: 1,
        unified_unpriced_count: 1,
      },
      by_day: [],
      by_account: [],
      by_source: [],
      by_model: [],
      by_project: [
        { ...row("", 1, 9), label: "未归属项目", id: null },
        { ...row("mabiao", 1, 9), label: "未归属项目", id: 4 },
      ],
    };
    const names = summaryRows(summary, "en")
      .filter((cells) => cells[0] === "By project")
      .map((cells) => cells[1]);
    expect(names).toEqual(["No project", "未归属项目"]);
  });
});

describe("timelineRows", () => {
  it("flattens day segments with both costs", () => {
    const rows = timelineRows({
      days: [
        {
          day: "2026-03-01",
          segment_count: 1,
          total_tokens: 40,
          cost_snapshot: 9,
          unified_cost: 0.2,
          segments: [
            {
              id: 7,
              account_id: 2,
              account: "alice",
              source: "codex",
              session_id: "s-1",
              title: "改登录",
              project: "/w/mabiao",
              project_id: 3,
              project_name: "mabiao",
              model: "gpt-5",
              start: "2026-03-01T09:00:00Z",
              end: "2026-03-01T10:00:00Z",
              total_tokens: 40,
              cost_snapshot: 9,
              unified_cost: 0.2,
            },
          ],
        },
      ],
      segment_count: 1,
      total_tokens: 40,
      cost_snapshot: 9,
      unified_cost: 0.2,
      truncated: false,
    });
    expect(rows[0]?.[0]).toBe("日期");
    expect(rows[1]).toEqual([
      "2026-03-01",
      "alice",
      "改登录",
      "codex",
      "mabiao",
      "gpt-5",
      formatDateTime("2026-03-01T09:00:00Z"),
      formatDateTime("2026-03-01T10:00:00Z"),
      40,
      0.2,
      9,
    ]);
  });
});

describe("memberRows", () => {
  it("joins accounts with their coverage and tolerates members who never pushed", () => {
    const accounts: AccountView[] = [
      { id: 1, account: "root", role: "admin", active: true, created_at: "", deactivated_at: null },
      {
        id: 2,
        account: "alice",
        role: "member",
        active: false,
        created_at: "",
        deactivated_at: "",
      },
    ];
    const coverage: CoverageView[] = [
      {
        account_id: 2,
        account: "alice",
        active: false,
        device_count: 2,
        last_push_at: "2026-03-02T00:00:00Z",
        covered_through: "2026-03-01",
      },
    ];
    expect(memberRows(accounts, coverage)).toEqual([
      ["账号", "角色", "状态", "设备数", "最后推送时间", "已覆盖到"],
      ["root", "管理员", "正常", 0, null, null],
      ["alice", "成员", "已停用", 2, formatDateTime("2026-03-02T00:00:00Z"), "2026-03-01"],
    ]);
  });

  it("uses English headers and a different timestamp shape", () => {
    const accounts: AccountView[] = [
      { id: 1, account: "root", role: "admin", active: true, created_at: "", deactivated_at: null },
    ];
    const rows = memberRows(accounts, [], "en");
    expect(rows[0]).toEqual(["Account", "Role", "Status", "Devices", "Last push", "Covered through"]);
    expect(rows[1]?.[1]).toBe("Admin");
    const stamped = formatDateTime("2026-03-02T00:00:00Z", "en");
    expect(stamped).not.toBe(formatDateTime("2026-03-02T00:00:00Z", "zh-CN"));
    expect(stamped).toMatch(/\d{2}\/\d{2}\/2026/);
  });
});

const session: SessionListItem = {
  id: 1,
  account_id: 2,
  account: "alice",
  device_name: "mbp",
  source: "codex",
  session_id: "s-1",
  title: "改登录",
  project: "/w/mabiao",
  project_id: 3,
  project_name: "mabiao",
  model: "gpt-5",
  started_at: "2026-03-01T09:00:00Z",
  ended_at: "2026-03-01T10:00:00Z",
  event_count: 4,
  generated_by_work_notes: false,
  pushed_at: "2026-03-01T11:00:00Z",
};

describe("session exports", () => {
  it("localizes csv, json, and markdown headers", () => {
    const zh = sessionRows([session]);
    const en = sessionRows([session], "en");
    expect(zh[0]?.[0]).toBe("成员");
    expect(en[0]?.[0]).toBe("Member");
    expect(en[0]).toContain("Started");
    expect(en[1]?.[6]).toBe(formatDateTime(session.started_at, "en"));
    const json = sessionsAsJson([session], "en");
    expect(json).toContain('"Member"');
    expect(json).not.toContain("成员");
    const markdown = toMarkdown(en);
    expect(markdown.startsWith("| Member |")).toBe(true);
    expect(markdown).toContain("| --- |");
  });
});
