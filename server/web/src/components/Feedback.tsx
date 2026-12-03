import { useI18n } from "../i18n/provider";
import { translateError } from "../i18n/translate";

export function ErrorNote({ error, onRetry }: { error: Error; onRetry?: () => void }) {
  const { m, locale } = useI18n();
  return (
    <div
      role="alert"
      className="rounded-lg border border-destructive/30 bg-destructive/10 px-4 py-3 text-sm text-destructive shadow-[var(--shadow-card)]"
    >
      {translateError(error, m, locale)}
      {onRetry && (
        <button type="button" onClick={onRetry} className="ml-3 underline">
          {m.common.retry}
        </button>
      )}
    </div>
  );
}

export function Loading() {
  const { m } = useI18n();
  return <p className="py-8 text-center text-sm text-muted-foreground">{m.common.loading}</p>;
}

export function Empty({ children }: { children: string }) {
  return <p className="py-8 text-center text-sm text-muted-foreground">{children}</p>;
}
