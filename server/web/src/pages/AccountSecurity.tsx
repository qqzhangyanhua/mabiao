import { useCallback, useState, type FormEvent } from "react";
import { useAuth } from "../auth";
import { Button } from "../components/ui/button";
import { panelClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { ErrorNote, Loading } from "../components/Feedback";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { useAsync } from "../hooks";
import { cn } from "../lib/cn";

export function AccountSecurity() {
  const [open, setOpen] = useState(false);
  return (
    <details className={cn(panelClass, "p-4")} onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary className="cursor-pointer font-medium">账号安全</summary>
      {open ? <AccountSecurityForm /> : null}
    </details>
  );
}

function AccountSecurityForm() {
  const { api, profile, clearLogin } = useAuth();
  const load = useCallback(async () => {
    const [devices, tokens] = await Promise.all([api.devices(profile.id), api.loginTokens(profile.id)]);
    return { devices, tokens };
  }, [api, profile.id]);
  const { data, loading, error, reload } = useAsync(load);
  const [current, setCurrent] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<Error | null>(null);
  const [pending, setPending] = useState<{ label: string; run: () => Promise<void> } | null>(null);

  async function act(operation: () => Promise<void>) {
    setBusy(true);
    setActionError(null);
    try {
      await operation();
    } catch (caught) {
      setActionError(caught instanceof Error ? caught : new Error("操作失败"));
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
          <FieldLabel>当前密码</FieldLabel>
          <Input type="password" autoComplete="current-password" value={current} required onChange={(event) => setCurrent(event.target.value)} />
        </label>
        <label className="flex flex-col gap-1">
          <FieldLabel>新密码</FieldLabel>
          <Input type="password" autoComplete="new-password" value={password} required minLength={8} maxLength={256} onChange={(event) => setPassword(event.target.value)} />
        </label>
        <Button disabled={busy} type="submit">修改密码</Button>
        <p className="w-full text-muted-foreground">修改后，现有登录全部失效。请使用新密码重新登录。</p>
      </form>
      {loading ? <Loading /> : null}
      {error ? <ErrorNote error={error} onRetry={reload} /> : null}
      {actionError ? <ErrorNote error={actionError} /> : null}
      {data ? (
        <div className="grid gap-4 lg:grid-cols-2">
          <section>
            <h3 className="font-medium">推送设备</h3>
            <ul className="mt-2 divide-y divide-border">
              {data.devices.map((device) => (
                <li key={device.device_id} className="flex items-center justify-between gap-3 py-2">
                  <span className="min-w-0 break-all">{device.device_name}</span>
                  {device.revoked_at ? <span>已吊销</span> : (
                    <Button type="button" size="sm" variant="outline" disabled={busy}
                      onClick={() => setPending({ label: '吊销设备 ' + device.device_name, run: async () => {
                        await api.revokeDevice(profile.id, device.device_id);
                        reload();
                      } })}>吊销设备</Button>
                  )}
                </li>
              ))}
              {data.devices.length === 0 ? <li className="py-2 text-muted-foreground">尚无登记设备</li> : null}
            </ul>
          </section>
          <section>
            <h3 className="font-medium">活跃登录令牌</h3>
            <ul className="mt-2 divide-y divide-border">
              {data.tokens.map((token) => (
                <li key={token.id} className="flex items-center justify-between gap-3 py-2">
                  <span>{token.current ? "当前登录" : "登录 " + token.id} · {new Date(token.created_at).toLocaleString()}</span>
                  <Button type="button" size="sm" variant="outline" disabled={busy}
                    onClick={() => setPending({ label: "吊销登录 " + token.id, run: async () => {
                      await api.revokeToken(profile.id, token.id);
                      if (token.current) clearLogin();
                      else reload();
                    } })}>吊销令牌</Button>
                </li>
              ))}
            </ul>
          </section>
        </div>
      ) : null}
      <ConfirmDialog open={pending != null} title={(pending?.label ?? "") + "？"}
        description="该设备或登录令牌将立即失效。" confirmLabel="吊销" busy={busy}
        onCancel={() => setPending(null)} onConfirm={() => pending && void act(pending.run)} />
    </div>
  );
}
