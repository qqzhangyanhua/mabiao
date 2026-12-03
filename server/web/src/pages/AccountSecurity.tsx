import { useCallback, useState, type FormEvent } from "react";
import { clientFailure } from "../api/client";
import { useAuth } from "../auth";
import { useI18n } from "../i18n/provider";
import { formatDateTime } from "../lib/format";
import { Button } from "../components/ui/button";
import { panelClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { ErrorNote, Loading } from "../components/Feedback";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { useAsync } from "../hooks";
import { cn } from "../lib/cn";

export function AccountSecurity() {
  const { m } = useI18n();
  const [open, setOpen] = useState(false);
  return (
    <details className={cn(panelClass, "p-4")} onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="cursor-pointer font-medium">{m.account.title}</summary>
      {open ? <AccountSecurityForm /> : null}
    </details>
  );
}

function AccountSecurityForm() {
  const { api, profile, clearLogin } = useAuth();
  const { m, locale } = useI18n();
  const a = m.account;
  const load = useCallback(async () => {
    const [devices, tokens] = await Promise.all([api.devices(profile.id), api.loginTokens(profile.id)]);
    return { devices, tokens };
  }, [api, profile.id]);
  const { data, loading, error, reload } = useAsync(load);
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<Error | null>(null);
  const [pending, setPending] = useState<
    | { kind: "device"; name: string; run: () => Promise<void> }
    | { kind: "token"; id: number; run: () => Promise<void> }
    | null
  >(null);

  async function act(operation: () => Promise<void>) {
    setBusy(true);
    setActionError(null);
    try {
      await operation();
    } catch (caught) {
      setActionError(clientFailure("action_failed", caught));
    } finally {
      setBusy(false);
      setPending(null);
    }
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void act(async () => {
      await api.changePassword(profile.id, current, password);
      clearLogin();
    });
  }

  return (
    <div className="mt-4 space-y-4 text-sm">
      <form className="flex flex-wrap items-end gap-3" onSubmit={submit}>
        <label className="flex flex-col gap-1">
          <FieldLabel>{a.current}</FieldLabel>
          <Input type="password" autoComplete="current-password" value={current} required onChange={(event) => setCurrent(event.target.value)} />
        </label>
        <label className="flex flex-col gap-1">
          <FieldLabel>{a.next}</FieldLabel>
          <Input type="password" autoComplete="new-password" value={password} required minLength={8} maxLength={256} onChange={(event) => setPassword(event.target.value)} />
        </label>
        <Button disabled={busy} type="submit">{a.change}</Button>
        <p className="w-full text-muted-foreground">{a.hint}</p>
      </form>
      {loading ? <Loading /> : null}
      {error ? <ErrorNote error={error} onRetry={reload} /> : null}
      {actionError ? <ErrorNote error={actionError} /> : null}
      {data ? (
        <div className="grid gap-4 lg:grid-cols-2">
          <section>
            <h3 className="font-medium">{a.devices}</h3>
            <ul className="mt-2 divide-y divide-border">
              {data.devices.map((device) => (
                <li key={device.device_id} className="flex items-center justify-between gap-3 py-2">
                  <span className="min-w-0 break-all">{device.device_name}</span>
                  {device.revoked_at ? <span>{a.revoked}</span> : (
                    <Button type="button" size="sm" variant="outline" disabled={busy}
                      onClick={() => setPending({ kind: "device", name: device.device_name, run: async () => {
                        await api.revokeDevice(profile.id, device.device_id);
                        reload();
                      } })}>{a.revokeDevice}</Button>
                  )}
                </li>
              ))}
              {data.devices.length === 0 ? <li className="py-2 text-muted-foreground">{a.none}</li> : null}
            </ul>
          </section>
          <section>
            <h3 className="font-medium">{a.tokens}</h3>
            <ul className="mt-2 divide-y divide-border">
              {data.tokens.map((token) => (
                <li key={token.id} className="flex items-center justify-between gap-3 py-2">
                  <span>{token.current ? a.currentLogin : a.loginOf(token.id)} · {formatDateTime(token.created_at, locale)}</span>
                  <Button type="button" size="sm" variant="outline" disabled={busy}
                    onClick={() => setPending({ kind: "token", id: token.id, run: async () => {
                      await api.revokeToken(profile.id, token.id);
                      if (token.current) clearLogin();
                      else reload();
                    } })}>{a.revokeToken}</Button>
                </li>
              ))}
            </ul>
          </section>
        </div>
      ) : null}
      <ConfirmDialog open={pending != null}
        title={pending?.kind === "device" ? a.revokeDeviceTitle(pending.name) : pending?.kind === "token" ? a.revokeLogin(pending.id) : ""}
        description={a.confirmBody} confirmLabel={a.confirm} busy={busy}
        onCancel={() => setPending(null)} onConfirm={() => pending && void act(pending.run)} />
    </div>
  );
}
