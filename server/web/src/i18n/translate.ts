import { ApiError } from "../api/client";
import type { Catalog } from "./catalog";
import type { Locale } from "./locale";

function lookup(catalog: Catalog, key: string, error: ApiError): string | null {
  switch (key) {
    case "login_rate_limited": {
      const seconds = Number(error.message.match(/\d+/)?.[0] ?? 1);
      return catalog.errors.login_rate_limited(Number.isFinite(seconds) ? seconds : 1);
    }
    case "unknown":
      return catalog.errors.unknown(error.status);
    case "project_id_not_found":
    case "project_id_already_merged": {
      const id = error.message.match(/\d+/)?.[0] ?? "";
      return catalog.errors[key](id);
    }
    default: {
      if (!Object.hasOwn(catalog.errors, key)) return null;
      const entry = catalog.errors[key as keyof Catalog["errors"]];
      return typeof entry === "string" ? entry : null;
    }
  }
}

/** 中文沿用服务端原文，便于已有文案原样显示；英文按 reason，再按 code。 */
export function translateError(error: unknown, catalog: Catalog, locale: Locale): string {
  if (!(error instanceof ApiError)) {
    if (error instanceof Error && error.message) return error.message;
    return catalog.errors.unknown(0);
  }
  if (locale === "zh-CN" && error.message) return error.message;
  const specific =
    error.reason && error.reason !== error.code ? lookup(catalog, error.reason, error) : null;
  if (specific) return specific;
  return lookup(catalog, error.code, error) ?? catalog.errors.unknown(error.status);
}
