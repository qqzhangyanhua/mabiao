import { useMemo, useState } from "react";
import { useAuth } from "../auth";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { TablePager } from "../components/TablePager";
import { useAsync } from "../hooks";
import { useI18n } from "../i18n/provider";
import { downloadBlob, downloadCsv } from "../lib/csv";
import { sessionRows, sessionsAsJson, toMarkdown } from "../lib/export";
import { useHref } from "../view";

const PAGE_SIZE = 50;

export function SessionsPage() {
  const { api } = useAuth();
  const href = useHref();
  const { m, locale } = useI18n();
  const s = m.sessions;
  const [q, setQ] = useState("");
  const [source, setSource] = useState("");
  const [model, setModel] = useState("");
  const [submitted, setSubmitted] = useState({ q: "", source: "", model: "" });
  const [page, setPage] = useState(0);
  const [exportError, setExportError] = useState<Error | null>(null);
  const load = useMemo(
    () => () => api.sessions({}, PAGE_SIZE, page * PAGE_SIZE, undefined, submitted),
    [api, page, submitted],
  );
  const result = useAsync(load);

  async function exportFiltered(kind: "csv" | "json" | "md") {
    setExportError(null);
    try {
      const body = await api.exportSessions(submitted);
      const rows = sessionRows(body.sessions, locale);
      const files = m.export.sessions;
      if (kind === "csv") downloadCsv(files.csv, rows);
      if (kind === "json") {
        downloadBlob(
          files.json,
          new Blob([sessionsAsJson(body.sessions, locale)], { type: "application/json" }),
        );
      }
      if (kind === "md") {
        downloadBlob(files.md, new Blob([toMarkdown(rows)], { type: "text/markdown" }));
      }
    } catch (error: unknown) {
      setExportError(error instanceof Error ? error : new Error(String(error)));
    }
  }

  return (
    <div className="flex flex-col gap-4">
      <PageHeader title={s.title} subtitle={s.subtitle} />
      <form
        className="flex flex-wrap gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          setPage(0);
          setSubmitted({ q, source, model });
        }}
      >
        <input
          aria-label={s.keyword}
          className="rounded-md border bg-background px-2 py-1 text-sm"
          value={q}
          onChange={(event) => setQ(event.target.value)}
          placeholder={s.keywordPlaceholder}
        />
        <input
          aria-label={s.source}
          className="rounded-md border bg-background px-2 py-1 text-sm"
          value={source}
          onChange={(event) => setSource(event.target.value)}
          placeholder={s.source}
        />
        <input
          aria-label={s.model}
          className="rounded-md border bg-background px-2 py-1 text-sm"
          value={model}
          onChange={(event) => setModel(event.target.value)}
          placeholder={s.model}
        />
        <button type="submit" className="rounded-md bg-primary px-3 py-1 text-sm text-primary-foreground">
          {s.search}
        </button>
        <button type="button" className="rounded-md border px-3 py-1 text-sm" onClick={() => void exportFiltered("csv")}>
          {s.exportFiltered}
        </button>
        <button type="button" className="rounded-md border px-3 py-1 text-sm" onClick={() => void exportFiltered("json")}>
          {s.exportJson}
        </button>
        <button type="button" className="rounded-md border px-3 py-1 text-sm" onClick={() => void exportFiltered("md")}>
          {s.exportMarkdown}
        </button>
      </form>
      {exportError && <ErrorNote error={exportError} />}
      {result.loading && <Loading />}
      {result.error && <ErrorNote error={result.error} />}
      {result.data && <p className="text-sm text-muted-foreground">{s.total(result.data.total)}</p>}
      {result.data && result.data.sessions.length === 0 && <Empty>{s.empty}</Empty>}
      {result.data && result.data.sessions.length > 0 && (
        <ul className="divide-y rounded-lg border">
          {result.data.sessions.map((session) => (
            <li key={session.id}>
              <a className="block px-3 py-2 hover:bg-muted" href={href({ page: "session", sessionId: session.id })}>
                <span className="font-medium">{session.title || m.common.untitled}</span>
                <span className="ml-2 text-xs text-muted-foreground">
                  {session.source} · {session.model} · {session.account}
                </span>
              </a>
            </li>
          ))}
        </ul>
      )}
      {result.data && (
        <TablePager
          page={page}
          pageCount={Math.max(1, Math.ceil(result.data.total / PAGE_SIZE))}
          onPageChange={setPage}
        />
      )}
    </div>
  );
}
