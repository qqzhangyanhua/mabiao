import { Bot } from "lucide-react";
import { useMemo } from "react";
import { useAuth } from "../auth";
import { DimensionCards } from "../components/DimensionCards";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { SourceIcon } from "../components/SourceIcon";
import { usePageExports } from "../export-action";
import { useI18n } from "../i18n/provider";
import { useAsync } from "../hooks";
import { downloadCsv } from "../lib/csv";
import { UsageSection } from "../components/UsageSection";
import { summaryRows } from "../lib/export";
import { sourceLabel } from "../lib/source";
import { useScopeComposition } from "../useInsights";
import { useView } from "../view";

export function SourcesPage() {
  const { api, profile } = useAuth();
  const { m, locale } = useI18n();
  const view = useView();
  const { bounds, offset } = view;
  const load = useMemo(
    () => (bounds ? () => api.summary(bounds, offset) : null),
    [api, bounds, offset],
  );
  const summary = useAsync(load);
  const insights = useScopeComposition(bounds);
  const data = summary.data;

  usePageExports(
    useMemo(
      () => [
        {
          label: m.common.exportCsv,
          download: true,
          disabled: !data,
          onClick: () => data && downloadCsv(m.sources.file, summaryRows(data, locale)),
        },
      ],
      [data, locale, m],
    ),
  );

  return (
    <>
      <PageHeader
        icon={<Bot size={22} strokeWidth={1.8} />}
        title={m.sources.title}
        subtitle={profile.role === "admin" ? m.sources.all : m.sources.mine}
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
            title={m.sources.card}
            kind="source"
            rows={data.by_source}
            mode={view.mode}
            limit={null}
            splits={insights.sourceSplits}
            labelOf={(row) => sourceLabel(row.label)}
            markOf={(row) => (
              <span className="grid size-7 shrink-0 place-items-center">
                <SourceIcon source={row.key} size={22} />
              </span>
            )}
          />
          {insights.scope && (
            <UsageSection
              scope={insights.scope}
              showAccount={profile.role === "admin"}
              composition={insights.composition.data}
              costSource={insights.costSource}
              model={insights.model}
              onCostSource={insights.setCostSource}
              onModel={insights.setModel}
              isAdmin={profile.role === "admin"}
            />
          )}
        </>
      )}
    </>
  );
}
