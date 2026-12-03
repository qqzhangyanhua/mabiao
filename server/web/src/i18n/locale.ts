export type Locale = "zh-CN" | "en";

export const LOCALE_KEY = "mabiao.web.locale";

export function isLocale(value: string | null): value is Locale {
  return value === "zh-CN" || value === "en";
}

/** 已保存的偏好优先；否则简体中文环境用 zh-CN，其余用 en。 */
export function readLocale(): Locale {
  try {
    const saved = localStorage.getItem(LOCALE_KEY);
    if (isLocale(saved)) return saved;
  } catch {
    // 隐私模式读不到时按浏览器语言。
  }
  const language = navigator.language.toLowerCase();
  return language.startsWith("zh") ? "zh-CN" : "en";
}

export function writeLocale(locale: Locale): void {
  try {
    localStorage.setItem(LOCALE_KEY, locale);
  } catch {
    // 这次会话里的选择仍然生效。
  }
}
