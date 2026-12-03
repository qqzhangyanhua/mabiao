import { AccountSecurity } from "./AccountSecurity";
import { ChartColumn } from "lucide-react";
import { useCallback, useMemo, useState } from "react";
import { useAuth } from "../auth";
import { BackLink } from "../components/BackLink";
import { BehaviorPanel } from "../components/BehaviorPanel";
import { DeviceList } from "../components/DeviceList";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import {
  generatedParam,
  type GeneratedFilter,
} from "../components/GeneratedFilter";
import { SessionListSection } from "../components/SessionListSection";
import { SessionTable } from "../components/SessionTable";
import { SummaryView } from "../components/SummaryView";
import { TablePager } from "../components/TablePager";
import { UsageSection } from "../components/UsageSection";
import { usePageExports } from "../export-action";
import { useI18n } from "../i18n/provider";
import { useAsync } from "../hooks";
import { downloadCsv } from "../lib/csv";
import { sessionRows, summaryRows } from "../lib/export";
import { useScopeBehavior, useScopeComposition } from "../useInsights";
import { useView } from "../view";

const PAGE_SIZE = 50;

export function MemberPage({ accountId }: { accountId: number }) {
  const { api, profile } = useAuth();
  const { m, locale } = useI18n();
  const view = useView();
  const { bounds, offset } = view;
  const [page, setPage] = useState(0);
  const [generated, setGenerated] = useState<GeneratedFilter>("all");
  const scope = useMemo(
    () => (bounds ? { ...bounds, accountId } : null),
    [bounds, accountId],
  );
  const insights = useScopeComposition(scope);
  const behavior = useScopeBehavior(scope);
  const loadDevices = useCallback(() => api.devices(accountId), [api, accountId]);
  const devices = useAsync(loadDevices);

  const loadName = useCallback(
    async () =>
      profile.role === "admin"
        ? ((await api.accounts()).find((a) => a.id === accountId)?.account ?? m.members.fallbackName(accountId))
        : profile.account,
    [api, profile, accountId, m],
  );
  const name = useAsync(loadName);

  const loadSummary = useMemo(
    () => (bounds ? () => api.summary({ ...bounds, accountId }, offset) : null),
    [api, bounds, offset, accountId],
  );
  const summary = useAsync(loadSummary);

  const loadSessions = useMemo(
    () =>
      bounds
        ? () =>
            api.sessions(
              { ...bounds, accountId },
              PAGE_SIZE,
              page * PAGE_SIZE,
              generatedParam(generated),
            )
        : null,
    [api, bounds, accountId, page, generated],
  );
  const sessions = useAsync(loadSessions);

  const title = name.data ?? m.members.title;
  const pageCount = sessions.data ? Math.max(1, Math.ceil(sessions.data.total / PAGE_SIZE)) : 1;

  usePageExports(
    useMemo(
      () => [
        {
          label: m.members.summaryCsv,
          download: true,
          disabled: !summary.data,
          onClick: () =>
            summary.data && downloadCsv(m.members.summaryFile(title), summaryRows(summary.data, locale)),
        },
        {
          label: m.members.sessionsCsv,
          download: true,
          disabled: !sessions.data,
          onClick: () =>
            sessions.data &&
            downloadCsv(m.members.sessionsFile(title), sessionRows(sessions.data.sessions, locale)),
        },
      ],
      [summary.data, sessions.data, title, locale, m],
    ),
  );

  return (
    <>
      {profile.role === "admin" && accountId !== profile.id && (
        <BackLink current={{ page: "member", accountId }} fallback={{ page: "members" }} />
      )}
      <PageHeader
        icon={<ChartColumn size={22} strokeWidth={1.8} />}
        title={
          <>
            {title}
            {accountId === profile.id && (
              <span className="ml-2 text-sm font-normal text-muted-foreground">{m.common.me}</span>
            )}
          </>
        }
        subtitle={m.members.pushed}
      />
      {accountId === profile.id ? <AccountSecurity /> : null}
      {!bounds ? (
        <Empty>{m.range.incomplete}</Empty>
      ) : summary.error ? (
        <ErrorNote error={summary.error} onRetry={summary.reload} />
      ) : summary.loading || !summary.data ? (
        <Loading />
      ) : (
        <>
          <SummaryView
            summary={summary.data}
            mode={view.mode}
            range={{ fromDay: view.fromDay, toDay: view.toDay }}
            showAccounts={false}
            linkAccounts={false}
            sessions={sessions.data?.total}
            cacheHit={insights.cacheHit}
            onUnpriced={insights.showUnpriced}
            modelSplits={insights.modelSplits}
            sourceSplits={insights.sourceSplits}
            projectSplits={insights.projectSplits}
          />

          <DeviceList devices={devices} />
          {insights.scope && (
            <>
              <BehaviorPanel report={behavior} />
              <UsageSection
                scope={insights.scope}
                showAccount={false}
                composition={insights.composition.data}
                costSource={insights.costSource}
                model={insights.model}
                onCostSource={insights.setCostSource}
                onModel={insights.setModel}
                isAdmin={profile.role === "admin"}
              />
            </>
          )}

          <SessionListSection
            title={m.members.sessionTitle(sessions.data ? sessions.data.total : null)}
            generated={generated}
            onGeneratedChange={(value) => {
              setPage(0);
              setGenerated(value);
            }}
            footer={
              sessions.data ? (
                <TablePager page={page} pageCount={pageCount} onPageChange={setPage} />
              ) : null
            }
          >
            {sessions.error ? (
              <ErrorNote error={sessions.error} onRetry={sessions.reload} />
            ) : sessions.loading || !sessions.data ? (
              <Loading />
            ) : (
              <SessionTable sessions={sessions.data.sessions} />
            )}
          </SessionListSection>
        </>
      )}
    </>
  );
}
