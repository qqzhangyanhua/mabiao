import { afterEach, describe, expect, it } from "vitest";
import { setActiveLocale } from "../i18n/runtime";
import { appCopy } from "./appCopy";
import {
  contextCompletenessNote,
  contextLayerNote,
  contextMcpInitSummary,
} from "./conversationContext";
import { humanStatus } from "./format";
import { officialQuotaNotice } from "./officialQuotaDisplay";

afterEach(() => {
  setActiveLocale("zh-CN");
});

describe("appCopy", () => {
  it("keeps the Chinese sentence on zh-CN, including exact window labels", () => {
    expect(appCopy("5 小时")).toBe("5 小时");
    expect(appCopy("7 天")).toBe("7 天");
    expect(appCopy("预算")).toBe("预算");
    expect(appCopy("24 小时")).toBe("24 小时");
    expect(appCopy("预算 30d")).toBe("预算 30d");
    expect(appCopy("上下文采集不完整：gitRepos、mcp")).toBe("上下文采集不完整：gitRepos、mcp");
    expect(appCopy("配置 4 台 / 连上 2 台 / 失败 1 台 / 共注入 3 个工具")).toBe(
      "配置 4 台 / 连上 2 台 / 失败 1 台 / 共注入 3 个工具",
    );
    expect(appCopy("Claude Code 的扫描路径必须是绝对路径：rel")).toBe(
      "Claude Code 的扫描路径必须是绝对路径：rel",
    );
    expect(appCopy("读取 ~/.claude/CLAUDE.md 失败")).toBe("读取 ~/.claude/CLAUDE.md 失败");
    expect(appCopy("读取 Grok 刷新响应失败：timed out")).toBe("读取 Grok 刷新响应失败：timed out");
    expect(appCopy("读取 Copilot 额度响应失败：timed out")).toBe(
      "读取 Copilot 额度响应失败：timed out",
    );
    expect(appCopy("标准 5 小时")).toBe("标准 5 小时");
    expect(appCopy("7 天 Opus")).toBe("7 天 Opus");
    expect(appCopy("登录凭证还没保存，请在设置页重新导入")).toBe(
      "登录凭证还没保存，请在设置页重新导入",
    );
    expect(appCopy("不读取 settings.json。")).toBe("不读取 settings.json。");
  });

  it("translates the same sentences in English", () => {
    setActiveLocale("en");
    try {
      expect(appCopy("5 小时")).toBe("5 hours");
      expect(appCopy("7 天")).toBe("7 days");
      expect(appCopy("周")).toBe("Week");
      expect(appCopy("预算")).toBe("Budget");
      expect(appCopy("24 小时")).toBe("24 hours");
      expect(appCopy("3 分钟")).toBe("3 minutes");
      expect(appCopy("30 天")).toBe("30 days");
      expect(appCopy("预算 30d")).toBe("Budget 30d");
      expect(appCopy("7 天 Sonnet")).toBe("7-day Sonnet");
      expect(appCopy("上下文采集不完整：gitRepos、mcp")).toBe(
        "Context collection is incomplete: gitRepos, mcp",
      );
      expect(appCopy("配置 4 台 / 连上 2 台 / 失败 1 台 / 共注入 3 个工具")).toBe(
        "Configured 4 / connected 2 / failed 1 / 3 tools injected",
      );
      expect(appCopy("Claude Code 的扫描路径必须是绝对路径：rel")).toBe(
        "Claude Code scan paths must be absolute: rel",
      );
      expect(appCopy("未知来源：nope")).toBe("Unknown source: nope");
      expect(appCopy("读取 ~/.claude/CLAUDE.md 失败")).toBe("Could not read ~/.claude/CLAUDE.md");
      expect(appCopy("读取 Grok 刷新响应失败：timed out")).toBe(
        "Could not read Grok refresh response: timed out",
      );
      expect(appCopy("读取 Copilot 额度响应失败：timed out")).toBe(
        "Could not read Copilot quota response: timed out",
      );
      expect(appCopy("拉取 Claude 用量失败：HTTP 401")).toBe(
        "Could not fetch Claude usage: HTTP 401",
      );
      expect(appCopy("标准 5 小时")).toBe("Standard 5 hours");
      expect(appCopy("标准 周")).toBe("Standard week");
      expect(appCopy("标准 月")).toBe("Standard month");
      expect(appCopy("7 天 Opus")).toBe("7-day Opus");
      expect(appCopy("没有可打开的路径")).toBe("No path to open");
      expect(appCopy("无法在外部打开：Permission denied")).toBe(
        "Could not open externally: Permission denied",
      );
      expect(appCopy("登录凭证还没保存，请在设置页重新导入")).toBe(
        "The login credential has not been saved. Import it again in Settings.",
      );
      expect(appCopy("未配置密钥，请在设置页重新填写")).toBe(
        "No secret is configured. Enter it again in Settings.",
      );
      expect(appCopy("请填写密钥")).toBe("Enter the secret");
      expect(appCopy("不读取 settings.json。")).toBe("settings.json is not read.");
      expect(appCopy("Kimi Code 用量接口返回了空响应，请确认 base URL 与预设类型")).toBe(
        "Kimi Code usage endpoint returned an empty response. Check the base URL and preset.",
      );
      expect(appCopy("下列条目已注入本会话首轮上下文。")).toBe(
        "These entries were injected into the first turn of this session.",
      );
      expect(humanStatus("Claude Code 的扫描路径必须是绝对路径：rel")).toBe(
        "Claude Code scan paths must be absolute: rel",
      );
    } finally {
      setActiveLocale("zh-CN");
    }
  });

  it("translates context notes and quota notices without changing the Chinese default", () => {
    const manifest = {
      items: [],
      injected_note: "下列条目已注入本会话首轮上下文。",
      on_disk_note:
        "下列文件与 MCP server 名来自磁盘扫描，可能生效 / 磁盘存在，不是本轮一定进了上下文。",
      completeness_note: "上下文采集不完整：gitRepos、mcp",
      mcp_init_summary: "配置 4 台 / 连上 2 台 / 失败 1 台 / 共注入 3 个工具",
    };
    expect(contextLayerNote(manifest, "injected")).toContain("已注入");
    expect(contextCompletenessNote(manifest)).toBe("上下文采集不完整：gitRepos、mcp");
    expect(contextMcpInitSummary(manifest)).toBe("配置 4 台 / 连上 2 台 / 失败 1 台 / 共注入 3 个工具");
    expect(
      officialQuotaNotice({
        todo: "未配置密钥，请在设置页重新填写",
        error: null,
        windows: [],
      }),
    ).toEqual({
      kind: "todo",
      text: "未配置密钥，请在设置页重新填写",
    });

    setActiveLocale("en");
    try {
      expect(contextLayerNote(manifest, "injected")).toBe(
        "These entries were injected into the first turn of this session.",
      );
      expect(contextLayerNote(manifest, "on_disk_possible")).not.toMatch(/[\u4e00-\u9fff]/);
      expect(contextCompletenessNote(manifest)).toBe(
        "Context collection is incomplete: gitRepos, mcp",
      );
      expect(contextMcpInitSummary(manifest)).toBe(
        "Configured 4 / connected 2 / failed 1 / 3 tools injected",
      );
      expect(
        officialQuotaNotice({
          todo: "未配置密钥，请在设置页重新填写",
          error: "密钥无效或已失效，请在设置页更新密钥",
          windows: [],
        }),
      ).toEqual({
        kind: "todo",
        text: "No secret is configured. Enter it again in Settings.",
      });
      expect(
        officialQuotaNotice({
          todo: null,
          error: "密钥无效或已失效，请在设置页更新密钥",
          windows: [],
        }),
      ).toMatchObject({
        detail: "The secret is invalid or expired. Update it in Settings.",
      });
    } finally {
      setActiveLocale("zh-CN");
    }
  });
});
