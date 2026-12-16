import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { formatClock, humanStatus } from "../lib/format";
import type { AttributedCommit, AttributionGroup, AttributionSummary, Filter } from "../types";
import { SourceLabel } from "./SourceIcon";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function SessionCommitAttribution({ source, sessionId }: { source: string; sessionId: string }) {
  const [commits, setCommits] = useState<AttributedCommit[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function scan() {
    setBusy(true);
    setError(null);
    try {
      setCommits(await invoke<AttributedCommit[]>("get_session_commit_attribution", { source, sessionId }));
    } catch (caught: unknown) {
      setError(humanStatus(caught));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel stack">
      <h3>{t("会话产出归因")}</h3>
      <small>{t("启发式关联估算")}</small>
      <div><Button disabled={busy} onClick={() => void scan()}>{busy ? t("正在扫描…") : t("查看关联提交")}</Button></div>
      {error ? <p role="alert">{error}</p> : null}
      {commits?.length === 0 ? <p>{t("没有关联提交。此会话可能没有可用的本地 Git 项目。")}</p> : null}
      {commits && commits.length > 0 ? (
        <div className="table-scroll">
          <table>
            <thead><tr><th>{t("提交")}</th><th>{t("作者时间")}</th><th>{t("新增行")}</th><th>{t("删除行")}</th><th>{t("关联依据")}</th></tr></thead>
            <tbody>{commits.map((commit) => (
              <tr key={commit.hash}>
                <td><code title={commit.hash}>{commit.hash.slice(0, 12)}</code></td>
                <td>{formatClock(commit.authored_at)}</td>
                <td>{commit.additions.toLocaleString()}</td>
                <td>{commit.deletions.toLocaleString()}</td>
                <td>{commit.path_overlap ? t("路径重合（高置信）") : t("时间窗关联")}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      ) : null}
    </section>
  );
}

function AttributionTable({ groups, source }: { groups: AttributionGroup[]; source?: boolean }) {
  return (
    <div className="table-scroll">
      <table>
        <thead><tr><th>{source ? t("来源") : t("项目")}</th><th>{t("提交")}</th><th>{t("新增行")}</th><th>{t("删除行")}</th></tr></thead>
        <tbody>{groups.map(({ name, totals }) => (
          <tr key={name}>
            <td>{source ? <SourceLabel source={name} size={14} /> : name}</td>
            <td>{totals.commits.toLocaleString()}</td>
            <td>{totals.additions.toLocaleString()}</td>
            <td>{totals.deletions.toLocaleString()}</td>
          </tr>
        ))}</tbody>
      </table>
    </div>
  );
}

export function CommitAttributionSummary({ filter }: { filter: Filter }) {
  const [result, setResult] = useState<AttributionSummary | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function scan() {
    setBusy(true);
    setError(null);
    try {
      setResult(await invoke<AttributionSummary>("get_commit_attribution_summary", { filter }));
    } catch (caught: unknown) {
      setError(humanStatus(caught));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel commit-attribution-bar">
      <div className="commit-attribution-head">
        <div className="commit-attribution-copy">
          <h2>{t("会话产出归因")}</h2>
          <p className="panel-note">{t("启发式关联估算。每组按提交哈希去重。")}</p>
        </div>
        <Button size="sm" disabled={busy} onClick={() => void scan()}>
          {busy ? t("正在扫描…") : t("扫描筛选范围内的会话")}
        </Button>
      </div>
      {error ? <p role="alert">{error}</p> : null}
      {result?.total.commits === 0 ? <p className="panel-note">{t("此范围内没有关联提交或可用的本地 Git 项目。")}</p> : null}
      {result && result.total.commits > 0 ? (
        <div className="stack">
          <p className="panel-note">{t("共")} {result.total.commits.toLocaleString()} {t("个提交 · 新增")} {result.total.additions.toLocaleString()} {t("行 · 删除")} {result.total.deletions.toLocaleString()} {t("行")}</p>
          <AttributionTable groups={result.by_project} />
          <AttributionTable groups={result.by_source} source />
        </div>
      ) : null}
    </section>
  );
}
