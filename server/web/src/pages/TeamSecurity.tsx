import { useCallback, useState, type FormEvent } from "react";
import { useAuth } from "../auth";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { Button } from "../components/ui/button";
import { panelClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { tableClass, thClass, theadRowClass, trClass } from "../components/ui/table";
import { useAsync } from "../hooks";
import { cn } from "../lib/cn";
import type { ServiceKeyView } from "../api/types";

export function TeamSecurity() {
  const [panel, setPanel] = useState<"keys" | "audit" | null>(null);
  return (
    <section className={cn(panelClass, "space-y-4 p-4")}>
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" aria-expanded={panel === "keys"} onClick={() => setPanel(panel === "keys" ? null : "keys")}>服务密钥</Button>
        <Button variant="outline" aria-expanded={panel === "audit"} onClick={() => setPanel(panel === "audit" ? null : "audit")}>审计日志</Button>
      </div>
      {panel === "keys" ? <ServiceKeys /> : null}
      {panel === "audit" ? <AuditLogs /> : null}
    </section>
  );
}

function ServiceKeys() {
  const { api } = useAuth();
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
      setActionError(caught instanceof Error ? caught : new Error("服务密钥操作失败"));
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
      <p className="text-muted-foreground">服务密钥可读取团队用量聚合和工具行为汇总。</p>
      <form onSubmit={submit} className="flex flex-wrap items-end gap-3">
        <label className="flex flex-col gap-1"><FieldLabel>密钥名称</FieldLabel>
          <Input value={name} required maxLength={100} onChange={(event) => setName(event.target.value)} />
        </label>
        <label className="flex flex-col gap-1"><FieldLabel>过期时间（可选）</FieldLabel>
          <Input type="datetime-local" value={expiry} onChange={(event) => setExpiry(event.target.value)} />
        </label>
        <Button type="submit" disabled={busy}>签发服务密钥</Button>
      </form>
      {secret ? (
        <div className="space-y-2 rounded-md border border-border p-3" role="status">
          <p>请保存此密钥。明文只在签发后显示一次。</p>
          <Input aria-label="服务密钥明文" readOnly value={secret} onFocus={(event) => event.currentTarget.select()} />
          <Button type="button" variant="outline" size="sm" onClick={() => setSecret(null)}>隐藏密钥</Button>
        </div>
      ) : null}
      {error ? <ErrorNote error={error} onRetry={reload} /> : null}
      {actionError ? <ErrorNote error={actionError} /> : null}
      {loading ? <Loading /> : null}
      {data?.length === 0 ? <Empty>尚未签发服务密钥</Empty> : null}
      <ul className="divide-y divide-border">
        {data?.map((key) => (
          <li key={key.id} className="flex flex-wrap items-center justify-between gap-2 py-2">
            <span className="min-w-0 break-all">{key.name} · {key.revoked_at ? "已吊销" :
              key.expires_at ? new Date(key.expires_at).toLocaleString() + " 到期" : "长期有效"}</span>
            {!key.revoked_at ? <Button size="sm" variant="outline" disabled={busy} onClick={() => setPending(key)}>吊销</Button> : null}
          </li>
        ))}
      </ul>
      <ConfirmDialog open={pending != null} title="吊销服务密钥？" description={pending?.name ?? ""}
        confirmLabel="吊销" busy={busy} onCancel={() => setPending(null)} onConfirm={() => {
          if (pending) void act(() => api.revokeServiceKey(pending.id));
        }} />
    </div>
  );
}

const actions: Record<string, string> = {
  login_failed: "登录失败",
  login_rate_limited: "登录限流",
  account_created: "创建账号",
  account_deactivated: "停用账号",
  account_reactivated: "重新启用账号",
  account_password_changed: "自助修改密码",
  account_password_reset: "重置账号密码",
  account_role_changed: "修改账号角色",
  session_deleted: "删除会话",
  project_renamed: "项目改名",
  project_merged: "合并项目",
  service_key_created: "签发服务密钥",
  service_key_revoked: "吊销服务密钥",
};

function AuditLogs() {
  const { api } = useAuth();
  const [pages, setPages] = useState<number[]>([]);
  const before = pages.at(-1);
  const load = useCallback(() => api.auditLogs(before), [api, before]);
  const { data, error, loading, reload } = useAsync(load);

  return (
    <div className="space-y-3 text-sm">
      {loading ? <Loading /> : null}
      {error ? <ErrorNote error={error} onRetry={reload} /> : null}
      {data?.length === 0 ? <Empty>此页没有审计记录</Empty> : null}
      {data?.length ? (
        <div className="overflow-auto">
          <table className={tableClass}>
            <thead><tr className={theadRowClass}>
              {["时间", "操作", "操作账号 ID", "目标", "来源地址"].map((label) => <th key={label} className={thClass} scope="col">{label}</th>)}
            </tr></thead>
            <tbody>{data.map((row) => (
              <tr key={row.id} className={trClass}>
                <td className="px-4 py-2">{new Date(row.occurred_at).toLocaleString()}</td>
                <td className="px-4 py-2">{actions[row.action] ?? row.action}</td>
                <td className="px-4 py-2">{row.actor_account_id ?? "—"}</td>
                <td className="px-4 py-2 break-all">{row.target}</td>
                <td className="px-4 py-2">{row.client_address ?? "—"}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      ) : null}
      <div className="flex gap-2">
        <Button variant="outline" size="sm" disabled={loading || !pages.length} onClick={() => setPages(pages.slice(0, -1))}>较新记录</Button>
        <Button variant="outline" size="sm" disabled={loading || (data?.length ?? 0) < 100}
          onClick={() => { const last = data?.at(-1); if (last) setPages([...pages, last.id]); }}>更早记录</Button>
      </div>
    </div>
  );
}
