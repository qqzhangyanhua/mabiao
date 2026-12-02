import { useState, type FormEvent } from "react";
import type { AccountView } from "../api/types";
import { useAuth } from "../auth";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Button } from "../components/ui/button";
import { FieldLabel, Input } from "../components/ui/input";

export function MemberAccountActions({
  account, onUpdated, onError,
}: {
  account: AccountView;
  onUpdated: () => void;
  onError: (message: string) => void;
}) {
  const { api, profile, clearLogin } = useAuth();
  const [reset, setReset] = useState(false);
  const [password, setPassword] = useState("");
  const [confirmRole, setConfirmRole] = useState(false);
  const [busy, setBusy] = useState(false);
  const role = account.role === "admin" ? "member" : "admin";
  const roleLabel = role === "admin" ? "设为管理员" : "设为成员";

  async function act(operation: () => Promise<unknown>, signOut = false) {
    setBusy(true);
    try {
      await operation();
      setReset(false);
      setPassword("");
      if (signOut && profile.id === account.id) clearLogin();
      else onUpdated();
    } catch (error) {
      onError(error instanceof Error ? error.message : "账号操作失败");
    } finally {
      setBusy(false);
      setConfirmRole(false);
    }
  }

  function resetPassword(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void act(() => api.resetPassword(account.id, password), true);
  }

  return (
    <div className="flex flex-wrap items-center justify-end gap-2">
      {!account.active ? (
        <Button size="sm" variant="outline" disabled={busy} onClick={() => void act(() => api.reactivate(account.id))}>重新启用</Button>
      ) : null}
      <Button size="sm" variant="outline" disabled={busy} onClick={() => setConfirmRole(true)}>{roleLabel}</Button>
      <Button size="sm" variant="outline" disabled={busy} onClick={() => { setPassword(""); setReset(!reset); }}>重置密码</Button>
      {reset ? (
        <form className="flex w-full flex-wrap items-end justify-end gap-2" onSubmit={resetPassword}>
          <label className="flex flex-col gap-1 text-left">
            <FieldLabel>{account.account} 的新密码</FieldLabel>
            <Input type="password" autoComplete="new-password" value={password} required minLength={8} maxLength={256} onChange={(event) => setPassword(event.target.value)} />
          </label>
          <Button type="submit" size="sm" disabled={busy}>确认重置并吊销登录</Button>
        </form>
      ) : null}
      <ConfirmDialog open={confirmRole} title={roleLabel + "？"} description={account.account}
        confirmLabel={roleLabel} busy={busy} onCancel={() => setConfirmRole(false)}
        onConfirm={() => void act(async () => {
          await api.setRole(account.id, role);
          if (profile.id === account.id) await api.logout();
        }, true)} />
    </div>
  );
}
