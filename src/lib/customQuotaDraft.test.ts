import { describe, expect, it } from "vitest";
import {
  BLANK_CUSTOM_QUOTA_DRAFT,
  accessKeyPlaceholder,
  credentialHint,
  fetchInputsOf,
  needsAccessKeyId,
  implementedPresetLabels,
  requiresSecretReentry,
  secretPlaceholder,
  storedKeyReusable,
  submittedLowBalanceThreshold,
  submittedSecret,
  type CustomQuotaDraft,
} from "./customQuotaDraft";

function draft(patch: Partial<CustomQuotaDraft> = {}): CustomQuotaDraft {
  return {
    ...BLANK_CUSTOM_QUOTA_DRAFT,
    name: "公司的中转",
    baseUrl: "https://relay.example.com",
    secret: "sk-relay-123456",
    accessKeyId: "",
    savedBaseUrl: "https://relay.example.com",
    ...patch,
  };
}

describe("fetchInputsOf", () => {
  it("改名或改低余额阈值不作废已经测出来的结果", () => {
    // 名称与低余额阈值都不参与取数。为它清掉「读到 $19」只会让用户以为哪里出错了。
    expect(fetchInputsOf(draft({ name: "老板的中转" }))).toBe(fetchInputsOf(draft()));
    expect(fetchInputsOf(draft({ id: "custom:a3f9c1" }))).toBe(fetchInputsOf(draft()));
    expect(fetchInputsOf(draft({ lowBalanceThreshold: "20" }))).toBe(fetchInputsOf(draft()));
  });

  it("地址 / 类型 / 密钥一改就作废", () => {
    // 这三样任何一样变了，上一次读到的额度都是对着另一份配置打出来的。
    for (const patch of [
      { baseUrl: "https://new.example.com" },
      { preset: "deepseek" as const },
      { secret: "sk-rotated-999999" },
      { accessKeyId: "AKLTrotated" },
    ]) {
      expect(fetchInputsOf(draft(patch))).not.toBe(fetchInputsOf(draft()));
    }
  });

  it("首尾空格不算改动：后端本来就会剃掉", () => {
    // 地址末尾多敲一个空格、或密钥粘贴时带上换行，请求的仍是同一个地址、同一把钥匙。
    expect(fetchInputsOf(draft({ baseUrl: "  https://relay.example.com  " }))).toBe(
      fetchInputsOf(draft()),
    );
    expect(fetchInputsOf(draft({ secret: "  sk-relay-123456  " }))).toBe(fetchInputsOf(draft()));
    // 空串与只有空格都是「沿用已存的那把」，本就同义。
    expect(fetchInputsOf(draft({ secret: "   " }))).toBe(fetchInputsOf(draft({ secret: "" })));
  });

  it("带 /v1 的写法与根地址仍算两份输入", () => {
    // 归一化只在后端一份。前端不认识「这两个其实是同一个地址」，也不该假装认识——
    // 多测一次是小事，前端偷偷归一化才是这个功能最怕的那种漂移。
    expect(fetchInputsOf(draft({ baseUrl: "https://relay.example.com/v1" }))).not.toBe(
      fetchInputsOf(draft()),
    );
  });
});

describe("credentialHint", () => {
  it("NewAPI / OneAPI 提示填调模型的 sk- key，并交代点数不是美元", () => {
    const hint = credentialHint("newapi");
    expect(hint).toBe(
      "填调模型的 sk- key。站点后台若未开启「以货币形式显示额度」，金额一栏读到的是额度点数而不是美元；百分比不受影响。",
    );
  });

  it("LiteLLM Proxy 提示只需 virtual key，不需要 master key", () => {
    expect(credentialHint("litellm_proxy")).toBe("只需自己的 virtual key，不需要 master key。");
  });

  it("OpenAI 兼容计费无需额外令牌提示，OpenRouter 与三档纯余额预设交代地址与口径", () => {
    expect(credentialHint("openai_compatible")).toBeNull();
    expect(credentialHint("openrouter")).toContain("https://openrouter.ai");
    expect(credentialHint("deepseek")).toContain("https://api.deepseek.com");
    expect(credentialHint("siliconflow")).toContain("https://api.siliconflow.cn");
    expect(credentialHint("moonshot")).toContain("https://api.moonshot.cn");
  });

  it("四档套餐预设交代钥匙种类和默认地址", () => {
    expect(credentialHint("kimi_code")).toContain("Kimi Code");
    expect(credentialHint("minimax_coding")).toContain("MiniMax");
    expect(credentialHint("zhipu_coding")).toContain("不加 Bearer");
    expect(credentialHint("command_code")).toContain("Command Code");
    expect(credentialHint("command_code")).toContain("https://api.commandcode.ai");
    expect(credentialHint("volcengine_ark")).toContain("AccessKey ID");
    expect(credentialHint("volcengine_ark")).toContain("不是推理");
  });
});

describe("needsAccessKeyId", () => {
  it("只有火山方舟要第二把钥匙", () => {
    expect(needsAccessKeyId("volcengine_ark")).toBe(true);
    expect(needsAccessKeyId("openai_compatible")).toBe(false);
    expect(needsAccessKeyId("command_code")).toBe(false);
  });
});

describe("secretPlaceholder", () => {
  it("NewAPI 新建时同样提示 sk-，不再写成系统访问令牌", () => {
    expect(secretPlaceholder("newapi", false)).toBe("sk-…");
  });

  it("编辑时一律提示留空不改", () => {
    expect(secretPlaceholder("newapi", true)).toBe("不填就沿用现在这把");
    expect(secretPlaceholder("openai_compatible", true)).toBe("不填就沿用现在这把");
  });

  it("换了主机后提示必须重填", () => {
    expect(secretPlaceholder("openai_compatible", true, true)).toBe("更换地址后必须重填");
  });

  it("OpenAI 兼容计费新建时仍提示 sk-", () => {
    expect(secretPlaceholder("openai_compatible", false)).toBe("sk-…");
  });

  it("LiteLLM Proxy 新建时同样提示 sk-", () => {
    expect(secretPlaceholder("litellm_proxy", false)).toBe("sk-…");
  });
});

describe("accessKeyPlaceholder", () => {
  it("新建提示 AKLT，编辑留空不改，换主机必须重填", () => {
    expect(accessKeyPlaceholder(false)).toBe("AKLT…");
    expect(accessKeyPlaceholder(true)).toBe("不填就沿用现在这把");
    expect(accessKeyPlaceholder(true, true)).toBe("更换地址后必须重填");
  });
});

describe("implementedPresetLabels", () => {
  it("空列表、一档、多档都不冒出多余顿号或空书名号", () => {
    expect(implementedPresetLabels([])).toBe("");
    expect(implementedPresetLabels([{ label: "甲", supported: true }])).toBe("「甲」");
    expect(
      implementedPresetLabels([
        { label: "甲", supported: true },
        { label: "乙", supported: true },
      ]),
    ).toBe("「甲」、「乙」");
    expect(
      implementedPresetLabels([
        { label: "甲", supported: true },
        { label: "乙", supported: true },
        { label: "丙", supported: true },
      ]),
    ).toBe("「甲」、「乙」、「丙」");
  });

  it("只列出已实现的档，顺序跟传入的列表走", () => {
    expect(
      implementedPresetLabels([
        { label: "OpenAI 兼容计费", supported: true },
        { label: "DeepSeek", supported: false },
        { label: "OpenRouter", supported: false },
      ]),
    ).toBe("「OpenAI 兼容计费」");
  });
});

describe("storedKeyReusable", () => {
  it("同主机换路径或 /v1 写法仍可沿用", () => {
    expect(storedKeyReusable("https://relay.example.com", "https://relay.example.com/v1")).toBe(
      true,
    );
    expect(storedKeyReusable("https://relay.example.com/v1/", "https://Relay.Example.COM")).toBe(
      true,
    );
  });

  it("换了主机或协议就不能沿用", () => {
    expect(storedKeyReusable("https://relay.example.com", "https://evil.example.com")).toBe(false);
    expect(storedKeyReusable("https://relay.example.com", "http://localhost:4000")).toBe(false);
    expect(storedKeyReusable("http://localhost:4000", "http://127.0.0.1:4000")).toBe(false);
    expect(storedKeyReusable(null, "https://relay.example.com")).toBe(false);
  });
});

describe("requiresSecretReentry", () => {
  it("新建不走这条：本来就要填密钥", () => {
    expect(requiresSecretReentry(draft({ id: null, savedBaseUrl: null }))).toBe(false);
  });

  it("编辑时只有 origin 变了才要求重填", () => {
    expect(requiresSecretReentry(draft({ id: "custom:a3f9c1" }))).toBe(false);
    expect(
      requiresSecretReentry(
        draft({
          id: "custom:a3f9c1",
          baseUrl: "https://relay.example.com/v1",
        }),
      ),
    ).toBe(false);
    expect(
      requiresSecretReentry(
        draft({
          id: "custom:a3f9c1",
          baseUrl: "https://new.example.com",
        }),
      ),
    ).toBe(true);
  });
});

describe("submittedSecret", () => {
  it("留空表示沿用已存的那把，不是把密钥改成空", () => {
    // 界面上只有掩码，编辑名称或地址时留空才是常态。
    expect(submittedSecret("")).toBeNull();
    expect(submittedSecret("   ")).toBeNull();
  });

  it("填了就原样交出去", () => {
    expect(submittedSecret("sk-relay-123456")).toBe("sk-relay-123456");
    // 首尾空格交给后端剃：这里改写会让「我明明粘对了」变成一个查不出的问题。
    expect(submittedSecret("  sk-relay-123456  ")).toBe("  sk-relay-123456  ");
  });
});

describe("submittedLowBalanceThreshold", () => {
  it("留空表示不启用低余额告警", () => {
    expect(submittedLowBalanceThreshold("")).toEqual({ value: null, error: null });
    expect(submittedLowBalanceThreshold("   ")).toEqual({ value: null, error: null });
  });

  it("非负数字正常解析，负数或乱码给错误提示", () => {
    expect(submittedLowBalanceThreshold("20")).toEqual({ value: 20, error: null });
    expect(submittedLowBalanceThreshold(" 12.5 ")).toEqual({ value: 12.5, error: null });
    expect(submittedLowBalanceThreshold("0")).toEqual({ value: 0, error: null });
    expect(submittedLowBalanceThreshold("-5").error).toContain("非负");
    expect(submittedLowBalanceThreshold("abc").error).toContain("非负");
  });
});
