import {
  MODEL_FAMILY_REJECT_CONTAINS,
  MODEL_FAMILY_REJECT_EQUALS,
  MODEL_FAMILY_RULES,
  type ModelFamilyPattern,
  type ModelFamilyProvider,
} from "../generated/modelFamily";
import { t } from "../i18n/index";

export type ModelVendor = ModelFamilyProvider | "unknown";

const VENDOR_LABELS: Record<ModelVendor, string> = {
  openai: "OpenAI",
  anthropic: "Anthropic",
  google: "Google",
  xai: "xAI",
  deepseek: "DeepSeek",
  moonshot: "Moonshot",
  qwen: "通义千问",
  meta: "Meta",
  mistral: "Mistral",
  unknown: "未知供应商",
};

function normalizeVendorInput(value: string): string {
  return value.trim().toLowerCase();
}

function anchoredBoundary(normalized: string, text: string): boolean {
  if (!normalized.startsWith(text)) {
    return false;
  }
  const rest = normalized.slice(text.length);
  return rest.length === 0 || rest.startsWith(".") || rest.startsWith("-");
}

function patternMatches(normalized: string, pattern: ModelFamilyPattern): boolean {
  switch (pattern.kind) {
    case "contains":
      return normalized.includes(pattern.text);
    case "equals":
      return normalized === pattern.text;
    case "startsWith":
      return normalized.startsWith(pattern.text);
    case "anchoredBoundary":
      return anchoredBoundary(normalized, pattern.text);
    case "containsUnless":
      return normalized.includes(pattern.needle) && !normalized.includes(pattern.unless);
  }
}

function matchVendor(normalized: string): ModelVendor {
  if (
    MODEL_FAMILY_REJECT_EQUALS.some((item) => normalized === item) ||
    MODEL_FAMILY_REJECT_CONTAINS.some((item) => normalized.includes(item))
  ) {
    return "unknown";
  }
  for (const rule of MODEL_FAMILY_RULES) {
    if (rule.any.some((pattern) => patternMatches(normalized, pattern))) {
      return rule.provider;
    }
  }
  return "unknown";
}

/** 按模型名识别供应商；识别不出时再回退到 provider 字段。 */
export function resolveModelVendor(name: string, provider?: string | null): ModelVendor {
  const fromName = matchVendor(normalizeVendorInput(name));
  if (fromName !== "unknown") {
    return fromName;
  }
  if (provider) {
    return matchVendor(normalizeVendorInput(provider));
  }
  return "unknown";
}

export function vendorLabel(vendor: ModelVendor): string {
  return t(VENDOR_LABELS[vendor]);
}
