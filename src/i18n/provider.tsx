import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import {
  loadLocalePreference,
  saveLocalePreference,
  systemLocale,
  type Locale,
  type LocalePreference,
} from "./locale";
import { setActiveLocale, t, type MessageVars } from "./runtime";

type I18nValue = {
  preference: LocalePreference;
  locale: Locale;
  setPreference: (preference: LocalePreference) => void;
  t: (key: string, vars?: MessageVars) => string;
};

const I18nContext = createContext<I18nValue>({
  preference: "zh-CN",
  locale: "zh-CN",
  setPreference: () => undefined,
  t,
});

export function I18nProvider({ children }: { children: ReactNode }) {
  const [preference, setPreferenceState] = useState<LocalePreference>(loadLocalePreference);
  const [system, setSystem] = useState<Locale>(systemLocale);
  const locale = preference === "system" ? system : preference;
  setActiveLocale(locale);

  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key == null || event.key === "mabiao:locale") {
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
      t,
    }),
    [preference, locale],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  return useContext(I18nContext);
}
