import { useCallback, useState } from "react";
import type { Project } from "../api/types";
import { useAuth } from "../auth";
import { useAsync } from "../hooks";
import { useHref } from "../view";
import { ConfirmDialog } from "./ConfirmDialog";
import { ErrorNote } from "./Feedback";
import { Button } from "./ui/button";
import { glassClass } from "./ui/card";
import { FieldLabel, Input, NativeSelect } from "./ui/input";
import { useI18n } from "../i18n/provider";
import { cn } from "../lib/cn";

/**
 * 管理员手动改名、合并（覆盖 git remote / 目录名的自动归并）。
 * 合并不可撤销：历史会话与消耗记录改挂目标，之后同一个 remote 的推送也归到目标。
 */
export function ProjectAdmin({ project, onRenamed }: { project: Project; onRenamed: () => void }) {
  const { api } = useAuth();
  const { m } = useI18n();
  const href = useHref();
  const copy = m.projects;
  const [name, setName] = useState(project.name);
  const [targetId, setTargetId] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirmMerge, setConfirmMerge] = useState(false);
  const [error, setError] = useState<Error | undefined>();
  const loadProjects = useCallback(() => api.adminProjects(), [api]);
  const projects = useAsync(loadProjects);
  const targets = (projects.data ?? []).filter((p) => p.id !== project.id);
  const target = targets.find((p) => String(p.id) === targetId);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(undefined);
    try {
      await action();
    } catch (e) {
      setError(e instanceof Error ? e : new Error(String(e)));
    } finally {
      setBusy(false);
    }
  }

  const rename = () =>
    run(async () => {
      await api.renameProject(project.id, name);
      onRenamed();
      projects.reload();
    });

  const merge = () =>
    run(async () => {
      if (!target) return;
      const result = await api.mergeProject(project.id, target.id);
      window.location.hash = href({ page: "project", projectId: result.project.id });
    });

  return (
    <section className={cn(glassClass, "space-y-4 p-4")}>
      <h2 className="text-sm font-medium">{copy.adminTitle}</h2>
      <p className="text-xs text-muted-foreground">
        {copy.basis}
        {project.git_remote ? copy.byRemote(project.git_remote) : copy.byDir}
        {copy.fix}
      </p>
      {error && <ErrorNote error={error} />}
      <div className="flex flex-wrap items-end gap-2 text-sm">
        <label className="flex flex-col gap-1">
          <FieldLabel>{copy.name}</FieldLabel>
          <Input
            value={name}
            onChange={(e) => setName(e.target.value)}
            maxLength={200}
            className="w-64"
          />
        </label>
        <Button
          type="button"
          variant="outline"
          disabled={busy || name.trim() === "" || name.trim() === project.name}
          onClick={() => void rename()}
        >
          {copy.rename}
        </Button>
      </div>
      <div className="flex flex-wrap items-end gap-2 text-sm">
        <label className="flex flex-col gap-1">
          <FieldLabel>{copy.into}</FieldLabel>
          <NativeSelect
            value={targetId}
            onChange={(e) => setTargetId(e.target.value)}
            className="w-64"
          >
            <option value="">{copy.pick}</option>
            {targets.map((p) => (
              <option key={p.id} value={p.id}>
                {copy.option(p.name, p.session_count, p.usage_record_count)}
              </option>
            ))}
          </NativeSelect>
        </label>
        <Button type="button" variant="destructive" disabled={busy || !target} onClick={() => setConfirmMerge(true)}>
          {copy.merge}
        </Button>
      </div>
      <ConfirmDialog
        open={confirmMerge && !!target}
        title={copy.mergeTitle}
        description={copy.mergeBody(project.name, target?.name ?? "")}
        confirmLabel={copy.confirm}
        busyLabel={copy.busy}
        busy={busy}
        onConfirm={() => void merge().finally(() => setConfirmMerge(false))}
        onCancel={() => setConfirmMerge(false)}
      />
    </section>
  );
}
