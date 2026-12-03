import { Clock, Coins, Folder, Layers, UserRound, Wallet } from "lucide-react";
import { useMemo, useState } from "react";
import { useAuth } from "../auth";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { FilterSelect } from "../components/FilterSelect";
import { PageHeader } from "../components/PageHeader";
import { SourceIcon } from "../components/SourceIcon";
import { WorkTimelineBoard } from "../components/WorkTimelineBoard";
import { usePageExports } from "../export-action";
import { useI18n } from "../i18n/provider";
import { useAsync } from "../hooks";
import { downloadCsv } from "../lib/csv";
import { timelineRows } from "../lib/export";
import { formatCost, formatTokens } from "../lib/format";
import { sourceLabel } from "../lib/source";
import { useView } from "../view";

export function WorkTimelinePage() {
  const { api, profile } = useAuth();
  const { m, locale } = useI18n();
  const t = m.timeline;
  const view = useView();
  const { bounds, offset, mode } = view;
  const [accountId, setAccountId] = useState<number | undefined>(
    profile.role === "admin" ? undefined : profile.id,
  );
  const [projectId, setProjectId] = useState<number | undefined>();
  const [source, setSource] = useState<string>("");

  const loadTimeline = useMemo(
    () =>
      bounds
        ? () =>
            api.workTimeline(
              {
                ...bounds,
                accountId: profile.role === "admin" ? accountId : profile.id,
                projectId,
                source: source || undefined,
              },
              offset,
            )
        : null,
    [api, bounds, offset, accountId, projectId, source, profile],
  );
  const timeline = useAsync(loadTimeline);

  const loadFilters = useMemo(
    () =>
      bounds
        ? () =>
            Promise.all([
              api.summary(
                { ...bounds, accountId: profile.role === "admin" ? accountId : profile.id },
                offset,
              ),
              profile.role === "admin" ? api.accounts() : Promise.resolve([]),
            ])
        : null,
    [api, bounds, offset, accountId, profile],
  );
  const filters = useAsync(loadFilters);
  const summary = filters.data?.[0];
  const accounts = filters.data?.[1] ?? [];

  const data = timeline.data;
  usePageExports(
    useMemo(
      () => [
        {
          label: m.common.exportCsv,
          download: true,
          disabled: !data || data.segment_count === 0,
          onClick: () => data && downloadCsv(m.export.timeline.file, timelineRows(data, locale)),
        },
      ],
      [data, locale, m],
    ),
  );

  const cost = data
    ? mode === "unified"
      ? data.unified_cost
      : data.cost_snapshot
    : 0;

  return (
    <>
      <PageHeader
        icon={<Clock size={22} strokeWidth={1.8} />}
        title={t.title}
        subtitle={t.subtitle}
      />
      <div className="glass flex w-fit max-w-full flex-wrap items-center gap-2 rounded-2xl p-1.5">
        {profile.role === "admin" && (
          <FilterSelect
            icon={<UserRound size={15} />}
            label={t.member}
            value={accountId ?? ""}
            onChange={(event) =>
              setAccountId(event.target.value ? Number(event.target.value) : undefined)
            }
          >
            <option value="">{t.allMembers}</option>
            {accounts.map((account) => (
              <option key={account.id} value={account.id}>
                {account.account}
              </option>
            ))}
          </FilterSelect>
        )}
        <FilterSelect
          icon={<Folder size={15} />}
          label={t.project}
          value={projectId ?? ""}
          onChange={(event) =>
            setProjectId(event.target.value ? Number(event.target.value) : undefined)
          }
        >
          <option value="">{t.allProjects}</option>
          {(summary?.by_project ?? [])
            .filter((row) => row.id !== null)
            .map((row) => (
              <option key={row.id} value={row.id ?? ""}>
                {row.label}
              </option>
            ))}
        </FilterSelect>
        <FilterSelect
          icon={source ? <SourceIcon source={source} size={15} /> : <Layers size={15} />}
          label={t.source}
          value={source}
          onChange={(event) => setSource(event.target.value)}
        >
          <option value="">{t.allSources}</option>
          {(summary?.by_source ?? []).map((row) => (
            <option key={row.key} value={row.key}>
              {sourceLabel(row.key)}
            </option>
          ))}
        </FilterSelect>
      </div>
      {!bounds ? (
        <Empty>{m.range.incomplete}</Empty>
      ) : timeline.error ? (
        <ErrorNote error={timeline.error} onRetry={timeline.reload} />
      ) : timeline.loading || !data ? (
        <Loading />
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2 text-sm tabular-nums">
            <span className="glass inline-flex items-center gap-2 rounded-full px-3.5 py-1.5">
              <Clock size={14} className="text-primary" aria-hidden="true" />
              <b className="font-semibold">{data.segment_count}</b>
              <span className="text-muted-foreground">{t.segments}</span>
            </span>
            <span className="glass inline-flex items-center gap-2 rounded-full px-3.5 py-1.5">
              <Coins size={14} className="text-chart-4" aria-hidden="true" />
              <b className="font-semibold">{formatTokens(data.total_tokens)}</b>
              <span className="text-muted-foreground">token</span>
            </span>
            <span className="glass inline-flex items-center gap-2 rounded-full px-3.5 py-1.5">
              <Wallet size={14} className="text-chart-3" aria-hidden="true" />
              <b className="font-semibold">{formatCost(cost)}</b>
            </span>
            {data.truncated ? (
              <span className="text-xs text-warning">{t.truncated}</span>
            ) : null}
          </div>
          <WorkTimelineBoard days={data.days} mode={mode} />
        </>
      )}
    </>
  );
}
