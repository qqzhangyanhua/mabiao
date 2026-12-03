import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { catalogOf, type Catalog } from "./catalog";
import { readLocale, writeLocale, type Locale } from "./locale";

interface I18nValue {
  locale: Locale;
  setLocale: (locale: Locale) => void;
  m: Catalog;
}

const I18nContext = createContext<I18nValue | null>(null);

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(readLocale);

  useEffect(() => {
    document.documentElement.lang = locale;
    document.title = catalogOf(locale).brand.product;
  }, [locale]);

  const value = useMemo<I18nValue>(
    () => ({
      locale,
      setLocale: (next) => {
        writeLocale(next);
        setLocaleState(next);
      },
      m: catalogOf(locale),
    }),
    [locale],
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  const value = useContext(I18nContext);
  if (!value) throw new Error("useI18n 只能在 I18nProvider 里用");
  return value;
}
