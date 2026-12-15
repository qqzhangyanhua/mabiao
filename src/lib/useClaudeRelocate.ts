import { useCallback, useState } from "react";
import { t } from "../i18n/index";
import type { ClaudeRelocateResultDto } from "../types";
import type { ClaudeRelocateCandidate } from "./claudeRelocate";

export function useClaudeRelocate({ onMutated }: { onMutated: () => void }) {
  const [candidates, setCandidates] = useState<ClaudeRelocateCandidate[] | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const open = useCallback((nextCandidates: ClaudeRelocateCandidate[]) => {
    if (nextCandidates.length === 0) {
      return;
    }
    setNotice(null);
    setCandidates(nextCandidates);
  }, []);

  const close = useCallback(() => {
    setCandidates(null);
  }, []);

  const handleRelocated = useCallback(
    (result: ClaudeRelocateResultDto) => {
      setCandidates(null);
      setNotice(
        t(
          "已迁移 Claude Code 项目会话至 {v0}（{v1} 场会话、{v2} 条用量记录已同步改键，原件已保留字节级备份）",
          {
            v0: result.target_project_path,
            v1: result.affected_sessions,
            v2: result.table_counts.usage_records,
          },
        ),
      );
      onMutated();
    },
    [onMutated],
  );

  return {
    candidates,
    notice,
    open,
    close,
    handleRelocated,
  };
}
