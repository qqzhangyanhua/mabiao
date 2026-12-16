import { activeLocale, hasEnMessage, t } from "../i18n/runtime";

/**
 * 界面上的后端原句。词条整句优先；中文值与键相同，所以中文直接原样返回，零词典零正则开销。
 * 带数字、路径或错误后缀的句子在英文下按稳定句式填空，不改 Rust 原文。
 */
export function appCopy(text: string): string {
  if (activeLocale() === "zh-CN") {
    return text;
  }
  return copy(text, 0);
}

function copy(text: string, depth: number): string {
  if (hasEnMessage(text)) {
    return t(text);
  }
  if (depth > 1) {
    return text;
  }
  const special = specialCopy(text);
  if (special != null) {
    return special;
  }
  for (const rule of RULES) {
    const hit = rule(text, depth);
    if (hit != null) {
      return hit;
    }
  }
  return text;
}

type Slot = "raw" | "name" | "copy";
type Rule = (text: string, depth: number) => string | null;

function fill(pattern: RegExp, key: string, slots: Slot[]): Rule {
  return (text, depth) => {
    const match = pattern.exec(text);
    if (!match) {
      return null;
    }
    const vars: Record<string, string> = {};
    slots.forEach((slot, index) => {
      const raw = match[index + 1] ?? "";
      if (slot === "name") {
        vars[`v${index}`] = t(raw);
      } else if (slot === "copy") {
        vars[`v${index}`] = copy(raw, depth + 1);
      } else {
        vars[`v${index}`] = raw;
      }
    });
    return t(key, vars);
  };
}

function specialCopy(text: string): string | null {
  const complete = /^上下文采集不完整：(.+)$/.exec(text);
  if (complete) {
    const parts = (complete[1] ?? "").split("、");
    return t("上下文采集不完整：{v0}", { v0: parts.join(t("、")) });
  }
  const mcp =
    /^配置 (\d+) 台 \/ 连上 (\d+) 台 \/ 失败 (\d+) 台 \/ 共注入 (\d+) 个工具$/.exec(text);
  if (mcp) {
    return t("配置 {v0} 台 / 连上 {v1} 台 / 失败 {v2} 台 / 共注入 {v3} 个工具", {
      v0: mcp[1] ?? "",
      v1: mcp[2] ?? "",
      v2: mcp[3] ?? "",
      v3: mcp[4] ?? "",
    });
  }
  const listed = /^「(.+)」暂未支持，当前只实现了(.+)$/.exec(text);
  if (listed) {
    return t("「{v0}」暂未支持，当前只实现了{v1}", {
      v0: t(listed[1] ?? ""),
      v1: quoteList(listed[2] ?? ""),
    });
  }
  const bare = /^「(.+)」暂未支持$/.exec(text);
  if (bare) {
    return t("「{v0}」暂未支持", { v0: t(bare[1] ?? "") });
  }
  return null;
}

function quoteList(raw: string): string {
  if (!raw) {
    return raw;
  }
  return raw
    .split("、")
    .map((part) => {
      const name = part.replace(/^「/, "").replace(/」$/, "");
      return t("「{v0}」", { v0: t(name) });
    })
    .join(t("、"));
}

const RULES: Rule[] = [
  fill(/^(\d+) 分钟$/, "{v0} 分钟", ["raw"]),
  fill(/^(\d+) 小时$/, "{v0} 小时", ["raw"]),
  fill(/^(\d+) 天$/, "{v0} 天", ["raw"]),
  fill(/^7 天 (.+)$/, "7 天 {v0}", ["raw"]),
  fill(/^预算 (\S+)$/, "预算 {v0}", ["raw"]),
  fill(/^(.+) 的扫描路径必须是绝对路径：(.+)$/, "{v0} 的扫描路径必须是绝对路径：{v1}", ["raw", "raw"]),
  fill(/^未知来源：(.+)$/, "未知来源：{v0}", ["raw"]),
  fill(/^读取 (.+) 失败：(.+)$/, "读取 {v0} 失败：{v1}", ["name", "raw"]),
  fill(/^读取 (.+)失败：(.+)$/, "读取 {v0}失败：{v1}", ["name", "raw"]),
  fill(/^读取 (.+) 失败$/, "读取 {v0} 失败", ["raw"]),
  fill(/^无法在外部打开：(.+)$/, "无法在外部打开：{v0}", ["raw"]),
  fill(
    /^(.+) 刚取数失败，(\d+) 分钟后自动重试；期间显示的是上次结果$/,
    "{v0} 刚取数失败，{v1} 分钟后自动重试；期间显示的是上次结果",
    ["name", "raw"],
  ),
  fill(/^「(.+)」已停用，先在设置页打开它$/, "「{v0}」已停用，先在设置页打开它", ["name"]),
  fill(/^这条自定义提供商已经不在了：(.+)$/, "这条自定义提供商已经不在了：{v0}", ["raw"]),
  fill(/^这条额度账号已经不在了：(.+)$/, "这条额度账号已经不在了：{v0}", ["raw"]),
  fill(/^未知的官方额度账号：(.+)$/, "未知的官方额度账号：{v0}", ["raw"]),
  fill(/^拉取 (.+)失败：HTTP (\d+)（(.+)）$/, "拉取 {v0}失败：HTTP {v1}（{v2}）", ["name", "raw", "raw"]),
  fill(/^拉取 (.+)失败：HTTP (\d+)$/, "拉取 {v0}失败：HTTP {v1}", ["name", "raw"]),
  fill(/^拉取 (.+)失败：(.+)$/, "拉取 {v0}失败：{v1}", ["name", "raw"]),
  fill(/^写入 (.+) 失败：(.+)$/, "写入 {v0} 失败：{v1}", ["name", "raw"]),
  fill(/^写入 (.+)失败：(.+)$/, "写入 {v0}失败：{v1}", ["name", "raw"]),
  fill(/^刷新登录失败：HTTP (\d+)$/, "刷新登录失败：HTTP {v0}", ["raw"]),
  fill(/^刷新 (.+)失败：(.+)$/, "刷新 {v0}失败：{v1}", ["name", "raw"]),
  fill(/^(.+) JSON 解析失败：(.+)$/, "{v0} JSON 解析失败：{v1}", ["name", "raw"]),
  fill(/^(.+) JSON 无效：(.+)$/, "{v0} JSON 无效：{v1}", ["name", "raw"]),
  fill(/^(.+) JSON 不是对象$/, "{v0} JSON 不是对象", ["name"]),
  fill(/^(.+) 不是合法 JSON：(.+)$/, "{v0} 不是合法 JSON：{v1}", ["name", "raw"]),
  fill(
    /^(.+)返回了空响应，请确认 base URL 填的是 LiteLLM Proxy 根地址$/,
    "{v0}返回了空响应，请确认 base URL 填的是 LiteLLM Proxy 根地址",
    ["name"],
  ),
  fill(
    /^(.+)返回了空响应，请确认 base URL 填的是中转站根地址$/,
    "{v0}返回了空响应，请确认 base URL 填的是中转站根地址",
    ["name"],
  ),
  fill(
    /^(.+)返回了空响应，请确认 base URL 与预设类型$/,
    "{v0}返回了空响应，请确认 base URL 与预设类型",
    ["name"],
  ),
  fill(
    /^(.+)返回的不是合法 JSON（多半是网页或登录页），请确认 base URL 与预设类型$/,
    "{v0}返回的不是合法 JSON（多半是网页或登录页），请确认 base URL 与预设类型",
    ["name"],
  ),
  fill(
    /^(.+)里没有 5 小时 \/ 7 天窗口，这把 key 可能不是套餐 key$/,
    "{v0}里没有 5 小时 / 7 天窗口，这把 key 可能不是套餐 key",
    ["name"],
  ),
  fill(
    /^(.+)里没有 usage，这个地址可能不是 OpenRouter 的 key 接口$/,
    "{v0}里没有 usage，这个地址可能不是 OpenRouter 的 key 接口",
    ["name"],
  ),
  fill(
    /^(.+)里没有 data，这个地址可能不是 Coding Plan 额度接口$/,
    "{v0}里没有 data，这个地址可能不是 Coding Plan 额度接口",
    ["name"],
  ),
  fill(
    /^(.+)里没有 spend，这个地址可能不是 LiteLLM Proxy 的 key 信息接口$/,
    "{v0}里没有 spend，这个地址可能不是 LiteLLM Proxy 的 key 信息接口",
    ["name"],
  ),
  fill(
    /^(.+)里没有套餐窗口，请确认账号开了 Coding Plan 或 Agent Plan$/,
    "{v0}里没有套餐窗口，请确认账号开了 Coding Plan 或 Agent Plan",
    ["name"],
  ),
  fill(/^(.+)里没有可用的额度窗口$/, "{v0}里没有可用的额度窗口", ["name"]),
  fill(/^(.+)里没有 model_remains$/, "{v0}里没有 model_remains", ["name"]),
  fill(/^(.+)里没有 limits$/, "{v0}里没有 limits", ["name"]),
  fill(/^(.+)返回了错误：(\S+) (.*)$/, "{v0}返回了错误：{v1} {v2}", ["name", "raw", "raw"]),
  fill(
    /^(.+) 授权服务返回异常（HTTP (\d+)），没有保存额度账号$/,
    "{v0} 授权服务返回异常（HTTP {v1}），没有保存额度账号",
    ["name", "raw"],
  ),
  fill(
    /^(.+) 授权失败：HTTP (\d+)，没有保存额度账号$/,
    "{v0} 授权失败：HTTP {v1}，没有保存额度账号",
    ["name", "raw"],
  ),
  fill(
    /^(.+) 授权没有完成（(.+)），没有保存额度账号$/,
    "{v0} 授权没有完成（{v1}），没有保存额度账号",
    ["name", "copy"],
  ),
  fill(/^无法打开浏览器：(.+)$/, "无法打开浏览器：{v0}", ["raw"]),
  fill(/^无法打开授权页面：(.+)$/, "无法打开授权页面：{v0}", ["raw"]),
  fill(/^无法打开验证页面：(.+)$/, "无法打开验证页面：{v0}", ["raw"]),
  fill(/^无法监听本地回调：(.+)$/, "无法监听本地回调：{v0}", ["raw"]),
  fill(/^无法打开 Cursor 设置：(.+)$/, "无法打开 Cursor 设置：{v0}", ["raw"]),
  fill(/^不支持的提供方：(.+)$/, "不支持的提供方：{v0}", ["raw"]),
  fill(/^启动 (.+) 隔离实例失败：(.+)$/, "启动 {v0} 隔离实例失败：{v1}", ["raw", "raw"]),
  fill(/^序列化凭证 JSON 失败：(.+)$/, "序列化凭证 JSON 失败：{v0}", ["raw"]),
  fill(/^序列化 AGY 凭证失败：(.+)$/, "序列化 AGY 凭证失败：{v0}", ["raw"]),
  fill(/^启动钥匙串工具失败：(.+)$/, "启动钥匙串工具失败：{v0}", ["raw"]),
  fill(/^写入钥匙串命令失败：(.+)$/, "写入钥匙串命令失败：{v0}", ["raw"]),
  fill(/^等待钥匙串工具失败：(.+)$/, "等待钥匙串工具失败：{v0}", ["raw"]),
  fill(/^刷新响应不是 JSON：(.+)$/, "刷新响应不是 JSON：{v0}", ["raw"]),
  fill(/^(.+) 登录凭证不是合法 JSON$/, "{v0} 登录凭证不是合法 JSON", ["name"]),
  fill(
    /^(.+) 凭证格式无法识别，请粘贴合法 JSON 或单行令牌$/,
    "{v0} 凭证格式无法识别，请粘贴合法 JSON 或单行令牌",
    ["name"],
  ),
  fill(
    /^OpenCode 登录已失效（(.+)），请重新运行 opencode 登录$/,
    "OpenCode 登录已失效（{v0}），请重新运行 opencode 登录",
    ["raw"],
  ),
  fill(/^Droid 登录凭证的(.+)解码失败：(.+)$/, "Droid 登录凭证的{v0}解码失败：{v1}", ["name", "raw"]),
  fill(/^Droid 登录凭证不是合法 UTF-8：(.+)$/, "Droid 登录凭证不是合法 UTF-8：{v0}", ["raw"]),
  fill(
    /^接口返回异常（HTTP (\d+)），请确认 base URL 与预设类型是否匹配$/,
    "接口返回异常（HTTP {v0}），请确认 base URL 与预设类型是否匹配",
    ["raw"],
  ),
  fill(/^(.+) 取数线程异常退出$/, "{v0} 取数线程异常退出", ["name"]),
  fill(
    /^(.+)。若使用第三方代理，可在设置页写入 statusline hook 后重试$/,
    "{v0}。若使用第三方代理，可在设置页写入 statusline hook 后重试",
    ["copy"],
  ),
];
