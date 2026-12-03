import { ChevronRight, MessagesSquare } from "lucide-react";
import { useCallback, useState } from "react";
import { useAuth } from "../auth";
import { BackLink } from "../components/BackLink";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { ContextManifestView } from "../components/ContextManifestView";
import { ErrorNote, Loading } from "../components/Feedback";
import { EventList } from "../components/EventList";
import { PageHeader } from "../components/PageHeader";
import { MetaPill, SourceBadge } from "../components/SourceBadge";
import { Badge } from "../components/ui/badge";
import { Button } from "../components/ui/button";
import { panelClass } from "../components/ui/card";
import { Segmented } from "../components/ui/segmented";
import { useAsync } from "../hooks";
import { cn } from "../lib/cn";
import { useI18n } from "../i18n/provider";
import type { CostMode } from "../lib/cost";
import { formatDateTime } from "../lib/format";
import { homeRoute } from "../lib/route";
import { useHref } from "../view";

function shortTitle(title: string, untitled: string): string {
  const text = (title || untitled).trim();
  return text.length > 36 ? `${text.slice(0, 36)}…` : text;
}

export function SessionPage({ sessionId }: { sessionId: number }) {
  const { api, profile } = useAuth();
  const { m, locale } = useI18n();
  const href = useHref();
  const [mode, setMode] = useState<CostMode>("unified");
  const [manifestOpen, setManifestOpen] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<Error | undefined>();
  const load = useCallback(() => api.sessionDetail(sessionId), [api, sessionId]);
  const detail = useAsync(load);

  const current = { page: "session", sessionId } as const;
  const home = homeRoute(profile.role, profile.id);
  if (detail.error)
    return (
      <>
        <BackLink current={current} fallback={home} />
        <ErrorNote error={detail.error} onRetry={detail.reload} />
      </>
    );
  if (detail.loading || !detail.data)
    return (
      <>
        <BackLink current={current} fallback={home} />
        <Loading />
      </>
    );
  const { session, usage, context_manifest: manifest } = detail.data;

  async function remove() {
    setDeleting(true);
    setDeleteError(undefined);
    try {
      await api.deleteSession(sessionId);
      window.location.hash = href({ page: "member", accountId: session.account_id });
    } catch (error) {
      setDeleteError(error instanceof Error ? error : new Error(String(error)));
      setDeleting(false);
      setConfirmOpen(false);
    }
  }

  const projectLabel = session.project_name ?? session.project ?? "—";

  return (
    <>
      <BackLink
        current={current}
        fallback={{ page: "member", accountId: session.account_id }}
      />
      <PageHeader
        icon={<MessagesSquare size={22} strokeWidth={1.8} />}
        title={
          <>
            {session.title || m.common.untitled}
            {session.generated_by_work_notes && (
              <Badge variant="secondary" className="ml-2 align-middle font-normal">
                {m.common.generated}
              </Badge>
            )}
          </>
        }
        subtitle={
          <span className="tabular-nums">
            {formatDateTime(session.started_at, locale)} – {formatDateTime(session.ended_at, locale)} ·{" "}
            {m.session.rounds(session.event_count, detail.data.redaction_count)}
          </span>
        }
        extra={
          <div className="flex items-center gap-2">
            <Segmented
              label={m.cost.group}
              value={mode}
              onChange={setMode}
              options={[
                { id: "unified", label: m.cost.unified },
                { id: "snapshot", label: m.cost.snapshot },
              ]}
              size="compact"
            />
            <Button
              type="button"
              variant="destructive"
              size="sm"
              disabled={deleting}
              onClick={() => setConfirmOpen(true)}
            >
              {m.session.remove}
            </Button>
          </div>
        }
      />
      {deleteError && <ErrorNote error={deleteError} />}
      <ConfirmDialog
        open={confirmOpen}
        title={m.session.removeTitle}
        description={m.session.removeBody(shortTitle(session.title, m.common.untitled))}
        confirmLabel={m.session.confirm}
        busyLabel={m.session.busy}
        busy={deleting}
        onConfirm={() => void remove()}
        onCancel={() => setConfirmOpen(false)}
      />

      <section className={cn(panelClass, "p-4")}>
        <div className="flex flex-wrap items-center gap-2">
          <MetaPill href={href({ page: "member", accountId: session.account_id })}>
            {session.account}
          </MetaPill>
          <SourceBadge source={session.source} />
          <MetaPill>{session.model}</MetaPill>
          {session.project_id !== null ? (
            <MetaPill href={href({ page: "project", projectId: session.project_id })}>
              {projectLabel}
            </MetaPill>
          ) : (
            <MetaPill>{projectLabel}</MetaPill>
          )}
          <MetaPill>{session.device_name}</MetaPill>
        </div>
      </section>

      <EventList
        events={detail.data.events}
        usage={usage}
        mode={mode}
        source={session.source}
        sessionId={String(sessionId)}
        startedAt={session.started_at}
        endedAt={session.ended_at}
      />

      <section className={cn(panelClass, "p-4")}>
        <button
          type="button"
          className="flex w-full items-center gap-1.5 text-left text-sm font-medium"
          aria-expanded={manifestOpen}
          onClick={() => setManifestOpen((open) => !open)}
        >
          <ChevronRight
            className={cn("size-4 shrink-0 text-muted-foreground", manifestOpen && "rotate-90")}
            aria-hidden
          />
          {m.context.title}
        </button>
        {manifestOpen ? (
          <div className="mt-3">
            <ContextManifestView manifest={manifest} />
          </div>
        ) : null}
      </section>
    </>
  );
}
