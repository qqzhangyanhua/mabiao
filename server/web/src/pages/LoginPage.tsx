import { useState, type FormEvent } from "react";
import { ApiError } from "../api/client";
import { useGuest } from "../auth";
import { LocaleSwitch } from "../components/LocaleSwitch";
import { Button } from "../components/ui/button";
import { glassClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { useI18n } from "../i18n/provider";
import { translateError } from "../i18n/translate";
import { cn } from "../lib/cn";

export function LoginPage() {
  const { signIn } = useGuest();
  const { m, locale } = useI18n();
  const [account, setAccount] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await signIn(account.trim(), password);
    } catch (caught) {
      setError(caught instanceof ApiError ? caught : new ApiError(0, "invalid_credentials", ""));
      setBusy(false);
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center px-4">
      <div className={cn(glassClass, "w-full max-w-sm p-6")}>
        <form onSubmit={submit} className="space-y-4">
          <div className="flex items-center gap-3">
            <span className="grid size-9 place-items-center rounded-lg bg-primary text-sm font-semibold text-primary-foreground">
              {m.brand.mark}
            </span>
            <div className="min-w-0 flex-1">
              <h1 className="text-xl font-normal tracking-tight">{m.brand.product}</h1>
              <p className="text-sm text-muted-foreground">{m.login.subtitle}</p>
            </div>
            <LocaleSwitch />
          </div>
          <p className="text-sm text-muted-foreground">{m.login.hint}</p>
          <label className="flex flex-col gap-1 text-sm">
            <FieldLabel>{m.login.account}</FieldLabel>
            <Input
              value={account}
              onChange={(e) => setAccount(e.target.value)}
              autoComplete="username"
              required
            />
          </label>
          <label className="flex flex-col gap-1 text-sm">
            <FieldLabel>{m.login.password}</FieldLabel>
            <Input
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              autoComplete="current-password"
              required
            />
          </label>
          {error ? (
            <p role="alert" className="text-sm text-destructive">
              {translateError(error, m, locale)}
            </p>
          ) : null}
          <Button type="submit" disabled={busy} className="w-full">
            {busy ? m.login.busy : m.login.submit}
          </Button>
        </form>
      </div>
    </div>
  );
}
