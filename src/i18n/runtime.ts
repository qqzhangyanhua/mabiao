import type { Locale } from "./locale";

let current: Locale = "zh-CN";
let enCatalog: Record<string, string> | null = null;
let enCatalogPromise: Promise<Record<string, string>> | null = null;

export function activeLocale(): Locale {
  return current;
}

export function setActiveLocale(locale: Locale): void {
  current = locale;
}

export function registerEnCatalog(catalog: Record<string, string>): void {
  enCatalog = catalog;
}

export function hasEnCatalog(): boolean {
  return enCatalog !== null;
}

export function hasEnMessage(key: string): boolean {
  return enCatalog !== null && Object.prototype.hasOwnProperty.call(enCatalog, key);
}

export function ensureEnCatalog(): Promise<Record<string, string>> {
  if (enCatalog) {
    return Promise.resolve(enCatalog);
  }
  if (!enCatalogPromise) {
    enCatalogPromise = import("./messages/enOnly").then((mod) => {
      enCatalog = mod.enOnly;
      return mod.enOnly;
    });
  }
  return enCatalogPromise;
}

export type MessageVars = Record<string, string | number>;

function fill(template: string, vars: MessageVars | undefined): string {
  if (!vars) {
    return template;
  }
  return template.replace(/\{(\w+)\}/g, (_, name: string) => {
    const value = vars[name];
    return value == null ? "" : String(value);
  });
}

export function t(key: string, vars?: MessageVars): string {
  // 中文值与键完全一致（见 catalog.test.ts），默认中文启动零词典开销。
  const template =
    current === "en" && enCatalog && Object.prototype.hasOwnProperty.call(enCatalog, key)
      ? enCatalog[key]
      : key;
  return fill(template, vars);
}
