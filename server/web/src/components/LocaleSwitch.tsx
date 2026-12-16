import { cn } from "../lib/cn";
import { useI18n } from "../i18n/provider";
import type { Locale } from "../i18n/locale";

export function LocaleSwitch({ className }: { className?: string }) {
  const { locale, setLocale, m } = useI18n();
  const options: { id: Locale; label: string }[] = [
    { id: "zh-CN", label: m.locale.zh },
    { id: "en", label: m.locale.en },
  ];
  return (
    <div
      role="group"
      aria-label={m.locale.group}
      className={cn("inline-flex items-center rounded-lg border border-border bg-muted/80 p-0.5", className)}
    >
      {options.map((option) => (
        <button
          key={option.id}
          type="button"
          aria-pressed={locale === option.id}
          onClick={() => setLocale(option.id)}
          className={cn(
            "rounded-[6px] px-2 py-0.5 text-xs",
            locale === option.id
              ? "bg-card font-medium text-foreground shadow-[0_1px_2px_rgb(15_23_42/8%)] ring-1 ring-border"
              : "text-muted-foreground hover:text-foreground",
          )}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}
