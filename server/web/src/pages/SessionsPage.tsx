import { useMemo, useState } from "react";
import { useAuth } from "../auth";
import { Empty, ErrorNote, Loading } from "../components/Feedback";
import { PageHeader } from "../components/PageHeader";
import { useAsync } from "../hooks";
import { useHref } from "../view";

export function SessionsPage() {
  const { api } = useAuth();
  const href = useHref();
  const [q, setQ] = useState("");
  const [source, setSource] = useState("");
  const [model, setModel] = useState("");
  const [submitted, setSubmitted] = useState({ q: "", source: "", model: "" });
  const load = useMemo(
    () => () => api.sessions({}, 50, 0, undefined, submitted),
    [api, submitted],
  );
  const result = useAsync(load);

  return (
    <div className="flex flex-col gap-4">
      <PageHeader title="全部会话" subtitle="按关键词、来源和模型检索已推送的会话。管理员看全员，成员只看自己。" />
      <form
        className="flex flex-wrap gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          setSubmitted({ q, source, model });
        }}
      >
        <input
          aria-label="关键词"
          className="rounded-md border bg-background px-2 py-1 text-sm"
          value={q}
          onChange={(event) => setQ(event.target.value)}
          placeholder="中英文关键词"
        />
        <input
          aria-label="来源"
          className="rounded-md border bg-background px-2 py-1 text-sm"
          value={source}
          onChange={(event) => setSource(event.target.value)}
          placeholder="来源"
        />
        <input
          aria-label="模型"
          className="rounded-md border bg-background px-2 py-1 text-sm"
          value={model}
          onChange={(event) => setModel(event.target.value)}
          placeholder="模型"
        />
        <button type="submit" className="rounded-md bg-primary px-3 py-1 text-sm text-primary-foreground">
          检索
        </button>
        <button
          type="button"
          className="rounded-md border px-3 py-1 text-sm"
          onClick={() => {
            void api.exportSessions(submitted).then((body) => {
              const blob = new Blob([JSON.stringify(body, null, 2)], { type: "application/json" });
              const url = URL.createObjectURL(blob);
              const link = document.createElement("a");
              link.href = url;
              link.download = "sessions.json";
              link.click();
              URL.revokeObjectURL(url);
            });
          }}
        >
          导出筛选结果
        </button>
      </form>
      {result.loading && <Loading />}
      {result.error && <ErrorNote error={result.error} />}
      {result.data && result.data.sessions.length === 0 && <Empty>没有匹配的会话</Empty>}
      {result.data && result.data.sessions.length > 0 && (
        <ul className="divide-y rounded-lg border">
          {result.data.sessions.map((session) => (
            <li key={session.id}>
              <a className="block px-3 py-2 hover:bg-muted" href={href({ page: "session", sessionId: session.id })}>
                <span className="font-medium">{session.title || "（无标题）"}</span>
                <span className="ml-2 text-xs text-muted-foreground">
                  {session.source} · {session.model} · {session.account}
                </span>
              </a>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
