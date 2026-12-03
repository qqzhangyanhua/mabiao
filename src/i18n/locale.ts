export type Locale = "zh-CN" | "en";
export type LocalePreference = "system" | Locale;

export const LOCALE_STORAGE_KEY = "mabiao:locale";

const PREFERENCES: readonly LocalePreference[] = ["system", "zh-CN", "en"];

export function isLocalePreference(value: string | null): value is LocalePreference {
  return value === "system" || value === "zh-CN" || value === "en";
}

export function systemLocale(): Locale {
  if (typeof navigator === "undefined" || !navigator.language) {
    return "zh-CN";
  }
  return navigator.language.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
}

export function resolveLocale(preference: LocalePreference): Locale {
  return preference === "system" ? systemLocale() : preference;
}

export function loadLocalePreference(): LocalePreference {
  try {
    const raw = window.localStorage.getItem(LOCALE_STORAGE_KEY);
    if (isLocalePreference(raw)) {
      return raw;
    }
  } catch {
    // localStorage 不可用时沿用简体中文，避免首屏空白。
  }
  return "zh-CN";
}

export function saveLocalePreference(preference: LocalePreference): void {
  try {
    window.localStorage.setItem(LOCALE_STORAGE_KEY, preference);
  } catch {
    // 写失败只影响下次启动是否记住，当前界面仍切过去。
  }
}

export const LOCALE_PREFERENCE_VALUES = PREFERENCES;
