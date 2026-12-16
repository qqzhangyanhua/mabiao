import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  LOCALE_STORAGE_KEY,
  loadLocalePreference,
  saveLocalePreference,
  systemLocale,
  type Locale,
  type LocalePreference,
} from "./locale";
import { ensureEnCatalog, hasEnCatalog, setActiveLocale } from "./runtime";

type I18nValue = {
  preference: LocalePreference;
  locale: Locale;
  setPreference: (preference: LocalePreference) => void;
};

const I18nContext = createContext<I18nValue>({
  preference: "zh-CN",
  locale: "zh-CN",
  setPreference: () => undefined,
});

export function I18nProvider({ children }: { children: ReactNode }) {
  const [preference, setPreferenceState] = useState<LocalePreference>(loadLocalePreference);
  const [system, setSystem] = useState<Locale>(systemLocale);
  const [enReady, setEnReady] = useState<boolean>(hasEnCatalog);
  const locale = preference === "system" ? system : preference;
  setActiveLocale(locale);

  useEffect(() => {
    if (locale !== "en" || hasEnCatalog()) {
      return;
    }
    let cancelled = false;
    void ensureEnCatalog().then(() => {
      if (!cancelled) {
        setEnReady(true);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [locale]);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key == null || event.key === LOCALE_STORAGE_KEY) {
        setPreferenceState(loadLocalePreference());
      }
    };
    const onLanguage = () => setSystem(systemLocale());
    window.addEventListener("storage", onStorage);
    window.addEventListener("languagechange", onLanguage);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener("languagechange", onLanguage);
    };
  }, []);

  const value = useMemo<I18nValue>(
    () => ({
      preference,
      locale,
      setPreference: (next) => {
        saveLocalePreference(next);
        setPreferenceState(next);
      },
    }),
    // enReady 确保英文词典异步就绪后消费组件立刻重渲染。
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [preference, locale, enReady],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  return useContext(I18nContext);
}
