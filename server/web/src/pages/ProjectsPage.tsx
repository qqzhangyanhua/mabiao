import { Folder } from "lucide-react";
import { useMemo } from "react";
import { useAuth } from "../auth";
import { DimensionCards } from "../components/DimensionCards";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { usePageExports } from "../export-action";
import { useI18n } from "../i18n/provider";
import { useAsync } from "../hooks";
import { downloadCsv } from "../lib/csv";
import { summaryRows } from "../lib/export";
import { withIdleProjects } from "../lib/idleProjects";
import { projectBreakdownLabel } from "../lib/projectLabel";
import { useScopeComposition } from "../useInsights";
import { useHref, useView } from "../view";

export function ProjectsPage() {
  const { api, profile } = useAuth();
  const { m, locale } = useI18n();
  const view = useView();
  const href = useHref();
  const { bounds, offset } = view;
  const load = useMemo(
    () => (bounds ? () => api.summary(bounds, offset) : null),
    [api, bounds, offset],
  );
  const summary = useAsync(load);
  const liveLoad = useMemo(
    () => (profile.role === "admin" ? () => api.adminProjects() : null),
    [api, profile.role],
  );
  const live = useAsync(liveLoad);
  const insights = useScopeComposition(bounds);
  const data = summary.data;
  const rows = useMemo(() => {
    if (!data) return [];
    return profile.role === "admin" && live.data
      ? withIdleProjects(data.by_project, live.data)
      : data.by_project;
  }, [data, live.data, profile.role]);

  usePageExports(
    useMemo(
      () => [
        {
          label: m.common.exportCsv,
          download: true,
          disabled: !data,
          onClick: () => data && downloadCsv(m.projects.file, summaryRows(data, locale)),
        },
      ],
      [data, locale, m],
    ),
  );

  return (
    <>
      <PageHeader
        icon={<Folder size={22} strokeWidth={1.8} />}
        title={m.projects.title}
        subtitle={m.projects.subtitle}
      />
      {!bounds ? (
        <Empty>{m.range.incomplete}</Empty>
      ) : summary.error ? (
        <ErrorNote error={summary.error} onRetry={summary.reload} />
      ) : summary.loading || !data ? (
        <Loading />
      ) : (
        <>
          <DimensionCards
            title={profile.role === "admin" ? m.projects.all : m.projects.mine}
            rows={rows}
            mode={view.mode}
            splits={insights.projectSplits}
            labelOf={(row) => projectBreakdownLabel(row, m.timeline.unassigned)}
            limit={null}
            hrefOf={(row) => (row.id === null ? undefined : href({ page: "project", projectId: row.id }))}
          />
          {live.error && <ErrorNote error={live.error} onRetry={live.reload} />}
          {profile.role === "admin" && (
            <p className="text-xs text-muted-foreground">
              {m.projects.hint}
            </p>
          )}
        </>
      )}
    </>
  );
}
