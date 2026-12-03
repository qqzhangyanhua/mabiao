import { Folder } from "lucide-react";
import { useMemo } from "react";
import { useAuth } from "../auth";
import { DimensionCards } from "../components/DimensionCards";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { usePageExports } from "../export-action";
import { useAsync } from "../hooks";
import { downloadCsv } from "../lib/csv";
import { summaryRows } from "../lib/export";
import { withIdleProjects } from "../lib/idleProjects";
import { useScopeComposition } from "../useInsights";
import { useHref, useView } from "../view";

export function ProjectsPage() {
  const { api, profile } = useAuth();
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
          label: "导出 CSV",
          disabled: !data,
          onClick: () => data && downloadCsv("项目.csv", summaryRows(data)),
        },
      ],
      [data],
    ),
  );

  return (
    <>
      <PageHeader
        icon={<Folder size={22} strokeWidth={1.8} />}
        title="项目"
        subtitle="按项目汇总已推送用量"
      />
      {!bounds ? (
        <Empty>请选择完整的起止日期（结束不早于开始）</Empty>
      ) : summary.error ? (
        <ErrorNote error={summary.error} onRetry={summary.reload} />
      ) : summary.loading || !data ? (
        <Loading />
      ) : (
        <>
          <DimensionCards
            title={profile.role === "admin" ? "全员按项目" : "我的项目"}
            rows={rows}
            mode={view.mode}
            splits={insights.projectSplits}
            limit={null}
            hrefOf={(row) => (row.id === null ? undefined : href({ page: "project", projectId: row.id }))}
          />
          {live.error && <ErrorNote error={live.error} onRetry={live.reload} />}
          {profile.role === "admin" && (
            <p className="text-xs text-muted-foreground">
              自动归并认错了？进入项目页可以手动改名或合并。
            </p>
          )}
        </>
      )}
    </>
  );
}
