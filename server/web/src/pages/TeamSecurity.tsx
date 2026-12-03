import { useCallback, useState, type FormEvent } from "react";
import { clientFailure } from "../api/client";
import type { ServiceKeyView } from "../api/types";
import { useAuth } from "../auth";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { Button } from "../components/ui/button";
import { panelClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { tableClass, thClass, theadRowClass, trClass } from "../components/ui/table";
import { useAsync } from "../hooks";
import { useI18n } from "../i18n/provider";
import type { Catalog } from "../i18n/catalog";
import { cn } from "../lib/cn";
import { formatDateTime } from "../lib/format";

export function TeamSecurity() {
  const { m } = useI18n();
  const [panel, setPanel] = useState<"keys" | "audit" | null>(null);
  return (
    <section className={cn(panelClass, "space-y-4 p-4")}>
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" aria-expanded={panel === "keys"} onClick={() => setPanel(panel === "keys" ? null : "keys")}>{m.keys.title}</Button>
        <Button variant="outline" aria-expanded={panel === "audit"} onClick={() => setPanel(panel === "audit" ? null : "audit")}>{m.keys.audit}</Button>
      </div>
      {panel === "keys" ? <ServiceKeys /> : null}
      {panel === "audit" ? <AuditLogs /> : null}
    </section>
  );
}

function ServiceKeys() {
  const { api } = useAuth();
  const { m, locale } = useI18n();
  const k = m.keys;
  const load = useCallback(() => api.serviceKeys(), [api]);
  const { data, error, loading, reload } = useAsync(load);
  const [name, setName] = useState("");
  const [expiry, setExpiry] = useState("");
  const [secret, setSecret] = useState<string | null>(null);
  const [pending, setPending] = useState<ServiceKeyView | null>(null);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<Error | null>(null);

  async function act(operation: () => Promise<void>) {
    setBusy(true);
    setActionError(null);
    try {
      await operation();
      reload();
    } catch (caught) {
      setActionError(clientFailure("service_key_action_failed", caught));
    } finally {
      setBusy(false);
      setPending(null);
    }
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void act(async () => {
      const response = await api.createServiceKey(name.trim(), expiry ? new Date(expiry).toISOString() : null);
      setSecret(response.secret);
      setName("");
      setExpiry("");
    });
  }

  return (
    <div className="space-y-3 text-sm">
      <p className="text-muted-foreground">{k.hint}</p>
      <form onSubmit={submit} className="flex flex-wrap items-end gap-3">
        <label className="flex flex-col gap-1"><FieldLabel>{k.name}</FieldLabel>
          <Input value={name} required maxLength={100} onChange={(event) => setName(event.target.value)} />
        </label>
        <label className="flex flex-col gap-1"><FieldLabel>{k.expiry}</FieldLabel>
          <Input type="datetime-local" value={expiry} onChange={(event) => setExpiry(event.target.value)} />
        </label>
        <Button type="submit" disabled={busy}>{k.issue}</Button>
      </form>
      {secret ? (
        <div className="space-y-2 rounded-md border border-border p-3" role="status">
          <p>{k.saveOnce}</p>
          <Input aria-label={k.secret} readOnly value={secret} onFocus={(event) => event.currentTarget.select()} />
          <Button type="button" variant="outline" size="sm" onClick={() => setSecret(null)}>{k.hide}</Button>
        </div>
      ) : null}
      {error ? <ErrorNote error={error} onRetry={reload} /> : null}
      {actionError ? <ErrorNote error={actionError} /> : null}
      {loading ? <Loading /> : null}
      {data?.length === 0 ? <Empty>{k.empty}</Empty> : null}
      <ul className="divide-y divide-border">
        {data?.map((key) => (
          <li key={key.id} className="flex flex-wrap items-center justify-between gap-2 py-2">
            <span className="min-w-0 break-all">{key.name} · {key.revoked_at ? k.revoked :
              key.expires_at ? k.expires(formatDateTime(key.expires_at, locale)) : k.forever}</span>
            {!key.revoked_at ? <Button size="sm" variant="outline" disabled={busy} onClick={() => setPending(key)}>{k.revoke}</Button> : null}
          </li>
        ))}
      </ul>
      <ConfirmDialog open={pending != null} title={k.revokeTitle} description={pending?.name ?? ""}
        confirmLabel={k.revoke} busy={busy} onCancel={() => setPending(null)} onConfirm={() => {
          if (pending) void act(() => api.revokeServiceKey(pending.id));
        }} />
    </div>
  );
}

function auditAction(action: string, labels: Catalog["audit"]): string {
  switch (action) {
    case "login_failed":
    case "login_rate_limited":
    case "account_created":
    case "account_deactivated":
    case "account_reactivated":
    case "account_password_changed":
    case "account_password_reset":
    case "account_role_changed":
    case "session_deleted":
    case "project_renamed":
    case "project_merged":
    case "service_key_created":
    case "service_key_revoked":
    case "team_price_saved":
    case "team_price_deleted":
    case "price_snapshot_refreshed":
      return labels[action];
    default:
      return action;
  }
}

function AuditLogs() {
  const { api } = useAuth();
  const { m, locale } = useI18n();
  const [pages, setPages] = useState<number[]>([]);
  const before = pages.at(-1);
  const load = useCallback(() => api.auditLogs(before), [api, before]);
  const { data, error, loading, reload } = useAsync(load);
  const columns = [m.audit.time, m.audit.action, m.audit.actor, m.audit.target, m.audit.address];

  return (
    <div className="space-y-3 text-sm">
      {loading ? <Loading /> : null}
      {error ? <ErrorNote error={error} onRetry={reload} /> : null}
      {data?.length === 0 ? <Empty>{m.keys.auditEmpty}</Empty> : null}
      {data?.length ? (
        <div className="overflow-auto">
          <table className={tableClass}>
            <thead><tr className={theadRowClass}>
              {columns.map((label) => <th key={label} className={thClass} scope="col">{label}</th>)}
            </tr></thead>
            <tbody>{data.map((row) => (
              <tr key={row.id} className={trClass}>
                <td className="px-4 py-2">{formatDateTime(row.occurred_at, locale)}</td>
                <td className="px-4 py-2">{auditAction(row.action, m.audit)}</td>
                <td className="px-4 py-2">{row.actor_account_id ?? "—"}</td>
                <td className="px-4 py-2 break-all">{row.target}</td>
                <td className="px-4 py-2">{row.client_address ?? "—"}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      ) : null}
      <div className="flex gap-2">
        <Button variant="outline" size="sm" disabled={loading || !pages.length} onClick={() => setPages(pages.slice(0, -1))}>{m.keys.newer}</Button>
        <Button variant="outline" size="sm" disabled={loading || (data?.length ?? 0) < 100}
          onClick={() => { const last = data?.at(-1); if (last) setPages([...pages, last.id]); }}>{m.keys.older}</Button>
      </div>
    </div>
  );
}
