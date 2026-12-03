import { useState, type FormEvent } from "react";
import { ApiError, clientFailure } from "../api/client";
import type { AccountView } from "../api/types";
import { useAuth } from "../auth";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Button } from "../components/ui/button";
import { FieldLabel, Input } from "../components/ui/input";
import { useI18n } from "../i18n/provider";

export function MemberAccountActions({
  account, onUpdated, onError,
}: {
  account: AccountView;
  onUpdated: () => void;
  onError: (error: Error) => void;
}) {
  const { api, profile, clearLogin } = useAuth();
  const { m, locale } = useI18n();
  const [reset, setReset] = useState(false);
  const [password, setPassword] = useState("");
  const [confirmRole, setConfirmRole] = useState(false);
  const [busy, setBusy] = useState(false);
  const role = account.role === "admin" ? "member" : "admin";
  const roleLabel = role === "admin" ? m.members.makeAdmin : m.members.makeMember;
  const ask = (text: string) => (locale === "en" ? `${text}?` : `${text}？`);

  async function act(operation: () => Promise<unknown>, signOut = false) {
    setBusy(true);
    try {
      await operation();
      setReset(false);
      setPassword("");
      if (signOut && profile.id === account.id) clearLogin();
      else onUpdated();
    } catch (error) {
      onError(error instanceof ApiError ? error : clientFailure("account_action_failed", error));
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
        <Button size="sm" variant="outline" disabled={busy} onClick={() => void act(() => api.reactivate(account.id))}>{m.members.reactivate}</Button>
      ) : null}
      <Button size="sm" variant="outline" disabled={busy} onClick={() => setConfirmRole(true)}>{roleLabel}</Button>
      <Button size="sm" variant="outline" disabled={busy} onClick={() => { setPassword(""); setReset(!reset); }}>{m.members.reset}</Button>
      {reset ? (
        <form className="flex w-full flex-wrap items-end justify-end gap-2" onSubmit={resetPassword}>
          <label className="flex flex-col gap-1 text-left">
            <FieldLabel>{m.members.newPassword(account.account)}</FieldLabel>
            <Input type="password" autoComplete="new-password" value={password} required minLength={8} maxLength={256} onChange={(event) => setPassword(event.target.value)} />
          </label>
          <Button type="submit" size="sm" disabled={busy}>{m.members.confirmReset}</Button>
        </form>
      ) : null}
      <ConfirmDialog open={confirmRole} title={ask(roleLabel)} description={account.account}
        confirmLabel={roleLabel} busy={busy} onCancel={() => setConfirmRole(false)}
        onConfirm={() => void act(async () => {
          await api.setRole(account.id, role);
          if (profile.id === account.id) await api.logout();
        }, true)} />
    </div>
  );
}
