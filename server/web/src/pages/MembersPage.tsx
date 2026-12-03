import { MemberAccountActions } from "./MemberAccountActions";
import { TeamSecurity } from "./TeamSecurity";
import { Activity, UserRound, Users, Wallet } from "lucide-react";
import { useCallback, useMemo, useState, type FormEvent } from "react";
import { clientFailure } from "../api/client";
import type { AccountView, CoverageView } from "../api/types";
import { useAuth } from "../auth";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { MetricCard } from "../components/KpiColumn";
import { PageHeader } from "../components/PageHeader";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { glassClass, panelClass } from "../components/ui/card";
import { FieldLabel, Input } from "../components/ui/input";
import { Segmented } from "../components/ui/segmented";
import { numCellClass, tableClass, thClass, theadRowClass, trClass } from "../components/ui/table";
import { usePageExports } from "../export-action";
import { useI18n } from "../i18n/provider";
import { useAsync } from "../hooks";
import { cn } from "../lib/cn";
import { costOf } from "../lib/cost";
import { coverageStatus } from "../lib/coverage";
import { downloadCsv } from "../lib/csv";
import { memberRows } from "../lib/export";
import { formatCost, formatRelativeDay } from "../lib/format";
import { localOffsetMinutes, presetRange, queryBounds } from "../lib/range";
import { useHref, useView } from "../view";

function CreateMemberForm({ onCreated }: { onCreated: () => void }) {
  const { api } = useAuth();
  const { m } = useI18n();
  const [account, setAccount] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<Error | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.createMember(account.trim(), password);
      setAccount("");
      setPassword("");
      onCreated();
    } catch (e) {
      setError(clientFailure("create_failed", e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className={cn(glassClass, "p-4")}>
      <form onSubmit={submit} className="flex flex-wrap items-end gap-3 text-sm">
        <label className="flex flex-col gap-1">
          <FieldLabel>{m.members.newAccount}</FieldLabel>
          <Input
            value={account}
            onChange={(e) => setAccount(e.target.value)}
            required
            className="w-52"
          />
        </label>
        <label className="flex flex-col gap-1">
          <FieldLabel>{m.members.initialPassword}</FieldLabel>
          <Input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoComplete="new-password"
            required
            className="w-52"
          />
        </label>
        <Button type="submit" disabled={busy}>
          {m.members.create}
        </Button>
        {error && <ErrorNote error={error} />}
      </form>
    </div>
  );
}

function CoverageCell({
  account,
  coverage,
}: {
  account: AccountView;
  coverage: CoverageView | undefined;
}) {
  const { m } = useI18n();
  const status = coverage ? coverageStatus(coverage, new Date()) : "never";
  const text = coverage?.covered_through ?? m.members.never;
  if (!account.active || status === "ok") return <span>{text}</span>;
  return (
    <Badge variant="warning" title={m.members.gapTitle}>
      {text}
      {status === "stale" ? m.members.gap : ""}
    </Badge>
  );
}

type RoleFilter = "all" | "admin" | "member";

export function MembersPage() {
  const { api, profile } = useAuth();
  const { m, locale } = useI18n();
  const view = useView();
  const href = useHref();
  const load = useCallback(async () => {
    const [accounts, coverage] = await Promise.all([api.accounts(), api.coverage()]);
    return { accounts, coverage };
  }, [api]);
  const { data, error, loading, reload } = useAsync(load);
  const weekBounds = useMemo(() => {
    const now = new Date();
    const offset = localOffsetMinutes(now);
    return queryBounds(presetRange("7d", now, offset), offset);
  }, []);
  const loadWeek = useMemo(
    () => (weekBounds ? () => api.summary(weekBounds, localOffsetMinutes()) : null),
    [api, weekBounds],
  );
  const week = useAsync(loadWeek);
  const [actionError, setActionError] = useState<Error | null>(null);
  const [roleFilter, setRoleFilter] = useState<RoleFilter>("all");
  const [search, setSearch] = useState("");
  const [pendingDeactivate, setPendingDeactivate] = useState<AccountView | null>(null);
  const [deactivating, setDeactivating] = useState(false);

  async function deactivate(account: AccountView) {
    setDeactivating(true);
    setActionError(null);
    try {
      await api.deactivate(account.id);
      reload();
    } catch (e) {
      setActionError(clientFailure("deactivate_failed", e));
    } finally {
      setDeactivating(false);
      setPendingDeactivate(null);
    }
  }

  const coverageById = new Map(data?.coverage.map((c) => [c.account_id, c]));
  const spendById = new Map((week.data?.by_account ?? []).map((row) => [row.id, costOf(row, view.mode)]));
  const weekSpend = week.data
    ? view.mode === "unified"
      ? week.data.totals.unified_cost_total
      : week.data.totals.cost_snapshot_total
    : 0;
  const weekFromMs = weekBounds ? Date.parse(weekBounds.from) : 0;
  const activeThisWeek = (data?.coverage ?? []).filter((row) => {
    if (!row.last_push_at) return false;
    return Date.parse(row.last_push_at) >= weekFromMs;
  }).length;

  const filtered = (data?.accounts ?? []).filter((account) => {
    if (roleFilter !== "all" && account.role !== roleFilter) return false;
    if (search.trim() && !account.account.toLowerCase().includes(search.trim().toLowerCase()))
      return false;
    return true;
  });

  usePageExports(
    useMemo(
      () => [
        {
          label: m.common.exportCsv,
          download: true,
          disabled: !data,
          onClick: () => data && downloadCsv(m.export.members.file, memberRows(data.accounts, data.coverage, locale)),
        },
      ],
      [data, locale, m],
    ),
  );

  return (
    <>
      <PageHeader
        icon={<UserRound size={22} strokeWidth={1.8} />}
        title={m.members.title}
        subtitle={m.members.subtitle}
      />
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <MetricCard
          value={data ? String(data.accounts.length) : "…"}
          label={m.members.title}
          icon={<Users size={18} />}
          tone="violet"
        />
        <MetricCard
          value={data ? String(activeThisWeek) : "…"}
          label={m.members.active}
          hint={m.members.activeHint}
          icon={<Activity size={18} />}
          tone="emerald"
        />
        <MetricCard
          value={week.data ? formatCost(weekSpend) : "…"}
          label={m.members.weekCost}
          icon={<Wallet size={18} />}
          tone="amber"
        />
      </div>
      <CreateMemberForm onCreated={reload} />
      <TeamSecurity />
      {actionError && <ErrorNote error={actionError} />}
      <ConfirmDialog
        open={pendingDeactivate !== null}
        title={m.members.deactivateTitle(pendingDeactivate?.account ?? "")}
        description={m.members.deactivateBody}
        confirmLabel={m.members.confirmDeactivate}
        busyLabel={m.members.deactivating}
        busy={deactivating}
        onConfirm={() => pendingDeactivate && void deactivate(pendingDeactivate)}
        onCancel={() => setPendingDeactivate(null)}
      />
      <div className="glass flex w-fit max-w-full flex-wrap items-center gap-2 rounded-2xl p-1.5">
        <Segmented
          label={m.role.group}
          value={roleFilter}
          onChange={setRoleFilter}
          size="compact"
          options={[
            { id: "all", label: m.common.all },
            { id: "admin", label: m.role.admin },
            { id: "member", label: m.role.member },
          ]}
        />
        <Input
          aria-label={m.members.search}
          placeholder={m.members.search}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="h-8 max-w-xs text-sm"
        />
      </div>
      {error ? (
        <ErrorNote error={error} onRetry={reload} />
      ) : loading || !data ? (
        <Loading />
      ) : filtered.length === 0 ? (
        <Empty>{m.members.empty}</Empty>
      ) : (
        <div className={cn(panelClass, "overflow-x-auto")}>
          <table className={tableClass}>
            <caption className="sr-only">{m.members.caption}</caption>
            <thead>
              <tr className={theadRowClass}>
                <th scope="col" className={`px-4 py-2 ${thClass}`}>
                  {m.members.account}
                </th>
                <th scope="col" className={`px-4 py-2 ${thClass}`}>
                  {m.role.group}
                </th>
                <th scope="col" className={`px-4 py-2 ${thClass}`}>
                  {m.export.members.status}
                </th>
                <th scope="col" className={`px-4 py-2 ${thClass}`}>
                  {m.members.last}
                </th>
                <th scope="col" className={`px-4 py-2 ${numCellClass} ${thClass}`}>
                  {m.members.week}
                </th>
                <th scope="col" className={`px-4 py-2 ${numCellClass} ${thClass}`}>
                  {m.members.devices}
                </th>
                <th scope="col" className={`px-4 py-2 ${thClass}`}>
                  {m.members.covered}
                </th>
                <th scope="col" className="px-4 py-2" />
              </tr>
            </thead>
            <tbody>
              {filtered.map((account) => {
                const coverage = coverageById.get(account.id);
                return (
                  <tr key={account.id} className={trClass}>
                    <th scope="row" className="px-4 py-2 text-left font-normal">
                      <a
                        href={href({ page: "member", accountId: account.id })}
                        className="text-primary hover:underline"
                      >
                        {account.account}
                      </a>
                    </th>
                    <td className="px-4 py-2">{account.role === "admin" ? m.role.admin : m.role.member}</td>
                    <td className="px-4 py-2">
                      {account.active ? m.status.active : <span className="text-muted-foreground">{m.status.inactive}</span>}
                    </td>
                    <td className="px-4 py-2">{formatRelativeDay(coverage?.last_push_at ?? null, new Date(), locale)}</td>
                    <td className={`px-4 py-2 ${numCellClass}`}>
                      {formatCost(spendById.get(account.id) ?? 0)}
                    </td>
                    <td className={`px-4 py-2 ${numCellClass}`}>{coverage?.device_count ?? 0}</td>
                    <td className="px-4 py-2">
                      <CoverageCell account={account} coverage={coverage} />
                    </td>
                    <td className="px-4 py-2 text-right">
                      <MemberAccountActions account={account} onUpdated={reload} onError={setActionError} />
                      {account.active && account.id !== profile.id && (
                        <button
                          type="button"
                          onClick={() => setPendingDeactivate(account)}
                          className="text-destructive hover:underline"
                        >
                          {m.members.deactivate}
                        </button>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </>
  );
}
