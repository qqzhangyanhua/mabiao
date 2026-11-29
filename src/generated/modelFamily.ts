// 由模型族快照测试生成。不要手改。
// 重新生成：
// MABIAO_UPDATE_MODEL_FAMILY=1 cargo test --manifest-path src-tauri/Cargo.toml --lib tests::model_family::model_family_file_matches_committed_snapshot -- --exact

export const MODEL_FAMILY_REJECT_EQUALS = [
  "",
  "其他",
] as const;

export const MODEL_FAMILY_REJECT_CONTAINS = [
  "未知",
  "未标注",
] as const;

export const MODEL_FAMILY_RULES = [
  {
    provider: "anthropic",
    any: [
      { kind: "contains", text: "claude" },
      { kind: "contains", text: "anthropic" },
    ],
  },
  {
    provider: "xai",
    any: [
      { kind: "contains", text: "grok" },
      { kind: "contains", text: "xai" },
    ],
  },
  {
    provider: "deepseek",
    any: [
      { kind: "contains", text: "deepseek" },
    ],
  },
  {
    provider: "moonshot",
    any: [
      { kind: "contains", text: "kimi" },
      { kind: "contains", text: "moonshot" },
    ],
  },
  {
    provider: "qwen",
    any: [
      { kind: "contains", text: "qwen" },
      { kind: "contains", text: "qwq" },
    ],
  },
  {
    provider: "google",
    any: [
      { kind: "contains", text: "gemini" },
      { kind: "contains", text: "gemma" },
      { kind: "equals", text: "google" },
    ],
  },
  {
    provider: "meta",
    any: [
      { kind: "contains", text: "llama" },
      { kind: "contains", text: "meta" },
    ],
  },
  {
    provider: "mistral",
    any: [
      { kind: "contains", text: "mistral" },
      { kind: "contains", text: "mixtral" },
      { kind: "contains", text: "codestral" },
    ],
  },
  {
    provider: "openai",
    any: [
      { kind: "contains", text: "openai" },
      { kind: "contains", text: "chatgpt" },
      { kind: "contains", text: "gpt-" },
      { kind: "startsWith", text: "gpt" },
      { kind: "contains", text: "dall-e" },
      { kind: "contains", text: "dalle" },
      { kind: "contains", text: "whisper" },
      { kind: "anchoredBoundary", text: "o1" },
      { kind: "anchoredBoundary", text: "o2" },
      { kind: "anchoredBoundary", text: "o3" },
      { kind: "anchoredBoundary", text: "o4" },
      { kind: "containsUnless", needle: "codex", unless: "claude" },
    ],
  },
] as const;

export type ModelFamilyProvider = (typeof MODEL_FAMILY_RULES)[number]["provider"];

export type ModelFamilyPattern = (typeof MODEL_FAMILY_RULES)[number]["any"][number];
