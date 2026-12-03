import { en, zh, type MessageKey } from "./messages";
import type { Locale } from "./locale";

let current: Locale = "zh-CN";

export function activeLocale(): Locale {
  return current;
}

export function setActiveLocale(locale: Locale): void {
  current = locale;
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

export function translate(locale: Locale, key: string, vars?: MessageVars): string {
  const table = locale === "en" ? en : zh;
  const template = Object.prototype.hasOwnProperty.call(table, key)
    ? table[key as MessageKey]
    : key;
  return fill(template, vars);
}

export function t(key: string, vars?: MessageVars): string {
  return translate(current, key, vars);
}

export type { MessageKey };
