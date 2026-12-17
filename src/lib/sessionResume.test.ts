import { describe, expect, it } from "vitest";
import {
  prefixResumeCommand,
  powershellLiteral,
  sessionResumeHint,
  shellArg,
} from "./sessionResume";

describe("shellArg", () => {
  it("leaves safe identifiers unquoted", () => {
    expect(shellArg("7f9f9a2e-1b3c-4c7a-9b0e-abcdef012345")).toBe(
      "7f9f9a2e-1b3c-4c7a-9b0e-abcdef012345",
    );
    expect(shellArg("ses_abc123")).toBe("ses_abc123");
  });

  it("single-quotes values that need a shell-safe argument", () => {
    expect(shellArg("auth refactor")).toBe("'auth refactor'");
    expect(shellArg("it's-me")).toBe("'it'\\''s-me'");
  });
});

describe("powershellLiteral", () => {
  it("doubles single quotes inside a PowerShell literal", () => {
    expect(powershellLiteral("C:\\Users\\me\\it's")).toBe("'C:\\Users\\me\\it''s'");
  });
});

describe("prefixResumeCommand", () => {
  it("leaves the command alone when cwd is missing", () => {
    expect(prefixResumeCommand("codex resume abc", "")).toBe("codex resume abc");
    expect(prefixResumeCommand("codex resume abc", "   ")).toBe("codex resume abc");
    expect(prefixResumeCommand("codex resume abc", null)).toBe("codex resume abc");
  });

  it("prefixes a Unix cd when cwd is known", () => {
    expect(prefixResumeCommand("codex resume abc", "/work/app")).toBe(
      "cd /work/app && codex resume abc",
    );
    expect(prefixResumeCommand("codex resume abc", "/work/it's")).toBe(
      "cd '/work/it'\\''s' && codex resume abc",
    );
  });

  it("prefixes Set-Location on Windows", () => {
    expect(prefixResumeCommand("codex resume abc", "C:\\work\\app", true)).toBe(
      "Set-Location -LiteralPath 'C:\\work\\app'; codex resume abc",
    );
    expect(prefixResumeCommand("codex resume abc", "C:\\work\\it's", true)).toBe(
      "Set-Location -LiteralPath 'C:\\work\\it''s'; codex resume abc",
    );
  });
});

describe("sessionResumeHint", () => {
  it("builds source-specific resume commands", () => {
    expect(sessionResumeHint("codex", "abc-123").command).toBe("codex resume abc-123");
    expect(sessionResumeHint("claude", "auth-refactor").command).toBe(
      "claude --resume auth-refactor",
    );
    expect(sessionResumeHint("pi", "sess01").command).toBe("pi --session sess01");
    expect(sessionResumeHint("omp", "sess01").command).toBe("omp --session sess01");
    expect(sessionResumeHint("opencode", "ses_abc123").command).toBe(
      "opencode --session ses_abc123",
    );
    expect(sessionResumeHint("kimi", "wire-1").command).toBe("kimi --session wire-1");
    expect(sessionResumeHint("gemini", "a1b2c3d4").command).toBe("gemini --resume a1b2c3d4");
    expect(sessionResumeHint("grok", "g1").command).toBe("grok --resume g1");
    expect(sessionResumeHint("qwen", "q1").command).toBe("qwen --resume q1");
    expect(sessionResumeHint("factory", "droid-1").command).toBe("droid --resume droid-1");
    expect(sessionResumeHint("cursor_agent", "cur-1").command).toBe("cursor-agent --resume cur-1");
    expect(sessionResumeHint("copilot", "cp-1").command).toBe("copilot --resume=cp-1");
    expect(sessionResumeHint("agy", "g-1", { cwd: "AI" }).command).toBe("agy --conversation g-1");
    expect(sessionResumeHint("agy", "g-1", { cwd: "/work/AI", windows: false }).command).toBe(
      "cd /work/AI && agy --conversation g-1",
    );
    expect(sessionResumeHint("agy", "g-1", { cwd: "C:\\work\\AI", windows: true }).command).toBe(
      "Set-Location -LiteralPath 'C:\\work\\AI'; agy --conversation g-1",
    );
    expect(sessionResumeHint("agy", "g-1", { cwd: "AI\nid" }).command).toBeNull();
    expect(sessionResumeHint("qoder", "q-1").command).toBe("qodercli --resume q-1");
    expect(sessionResumeHint("qoder_cn", "qcn-1").command).toBe("qoderclicn --resume qcn-1");
    expect(sessionResumeHint("cline", "cl-1").command).toBe("cline --id cl-1");
    expect(sessionResumeHint("codebuddy", "cb-1").command).toBe("codebuddy --resume cb-1");
    expect(sessionResumeHint("trae", "trae-1").command).toBe("traex resume trae-1");
    expect(sessionResumeHint("goose", "20261017_1").command).toBe(
      "goose session --resume --session-id 20261017_1",
    );
    expect(sessionResumeHint("amp", "T-amp-1").command).toBe("amp threads continue T-amp-1");
  });

  it("prefixes cwd when the session has a project directory", () => {
    expect(
      sessionResumeHint("qoder", "q-1", { cwd: "/work/app", windows: false }).command,
    ).toBe("cd /work/app && qodercli --resume q-1");
    expect(
      sessionResumeHint("cline", "cl-1", { cwd: "D:\\src\\app", windows: true }).command,
    ).toBe("Set-Location -LiteralPath 'D:\\src\\app'; cline --id cl-1");
  });

  it("quotes session ids that are not shell-safe", () => {
    expect(sessionResumeHint("codex", "my session").command).toBe("codex resume 'my session'");
    expect(sessionResumeHint("copilot", "my session").command).toBe(
      "copilot --resume='my session'",
    );
  });

  it("returns a hint without command when the source has no CLI resume", () => {
    expect(sessionResumeHint("dsh", "sess-1")).toEqual({
      command: null,
      hint: "该来源暂无公开的 CLI 恢复命令，可复制会话 ID",
    });
    expect(sessionResumeHint("workbuddy", "wb-1").command).toBeNull();
    expect(sessionResumeHint("zcode", "z-1").command).toBeNull();
    expect(sessionResumeHint("alma", "a-1").command).toBeNull();
    expect(sessionResumeHint("hermes", "h-1").command).toBeNull();
    expect(sessionResumeHint("roo", "task-roo-1").command).toBeNull();
    expect(sessionResumeHint("kilo", "task-kilo-1").command).toBeNull();
    expect(sessionResumeHint("unknown", "sess-1").command).toBeNull();
  });

  it("returns a missing-id hint when the session id is blank", () => {
    expect(sessionResumeHint("codex", "  ")).toEqual({
      command: null,
      hint: "缺少会话 ID，无法生成恢复命令",
    });
  });

  it("safely quotes malicious cwd and session id on Unix and Windows", () => {
    const evilCwd = "/tmp/a b; $(touch /tmp/pwn) `id` 'q'";
    const evilId = "s; $(whoami) `uname` 'x'";
    expect(sessionResumeHint("codex", evilId, { cwd: evilCwd, windows: false }).command).toBe(
      "cd '/tmp/a b; $(touch /tmp/pwn) `id` '\\''q'\\''' && codex resume 's; $(whoami) `uname` '\\''x'\\'''",
    );
    expect(
      sessionResumeHint("claude", "s-1", { cwd: "-weird", windows: false }).command,
    ).toBe("cd -- -weird && claude --resume s-1");
    expect(
      sessionResumeHint("codex", "it's; $(calc)", { cwd: "C:\\work\\a'b", windows: true }).command,
    ).toBe("Set-Location -LiteralPath 'C:\\work\\a''b'; codex resume 'it''s; $(calc)'");
  });

  it("injects -c model_provider=<provider> for Codex when provided", () => {
    expect(
      sessionResumeHint("codex", "abc-123", {
        cwd: "/work/app",
        windows: false,
        codexModelProvider: "legacy-relay",
      }).command,
    ).toBe("cd /work/app && codex -c model_provider=legacy-relay resume abc-123");
    expect(
      sessionResumeHint("claude", "abc-123", {
        codexModelProvider: "legacy-relay",
        windows: false,
      }).command,
    ).toBe("claude --resume abc-123");
  });
});
