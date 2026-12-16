import { useMemo, useState } from "react";
import { Icon } from "../icons";
import { formatBytes, formatClock, projectLabel } from "../lib/format";
import type { ClaudeAutoMemoryRepo } from "../types";
import { EmptyState } from "./EmptyState";
import { Button } from "./ui/Button";
import { useToast } from "./ui/Toast";
import { t } from "../i18n/index";

export function InstructionClaudeMemory({
  repos,
  focusedDisplayPath = null,
}: {
  repos: ClaudeAutoMemoryRepo[];
  focusedDisplayPath?: string | null;
}) {
  const [openRepo, setOpenRepo] = useState<string | null>(() => {
    if (!focusedDisplayPath) {
      return null;
    }
    const matched = repos.find(
      (repo) =>
        focusedDisplayPath.startsWith(repo.display_path) ||
        repo.display_path === focusedDisplayPath,
    );
    return matched?.abs_path ?? null;
  });
  const [query, setQuery] = useState("");
  const toast = useToast();

  const totalBytes = useMemo(
    () => repos.reduce((sum, repo) => sum + repo.byte_size, 0),
    [repos],
  );

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) {
      return repos;
    }
    return repos.filter(
      (repo) =>
        repo.repo.toLowerCase().includes(needle) ||
        repo.display_path.toLowerCase().includes(needle) ||
        repo.files.some((file) => file.name.toLowerCase().includes(needle)),
    );
  }, [query, repos]);

  if (repos.length === 0) {
    return null;
  }

  async function copyMemory(content: string) {
    try {
      await navigator.clipboard.writeText(content);
      toast.push({ tone: "success", message: t("已复制正文") });
    } catch {
      // Clipboard may be unavailable.
    }
  }

  return (
    <section className="panel instruction-memory" id="instruction-claude-memory">
      <div className="panel-head">
        <div>
          <div className="instruction-section-title">
            <h2>{t("Claude 自动记忆")}</h2>
            <span className="instruction-count-pill">
              {t("{v0} 个仓库 · 共 {v1}", {
                v0: repos.length,
                v1: formatBytes(totalBytes),
              })}
            </span>
          </div>
          <p className="panel-note">
            {t("会话开始时会把各仓库 MEMORY.md 的开头注入上下文。这里只读，不能改也不能删。")}
          </p>
        </div>
        {repos.length > 4 ? (
          <div className="instruction-search-inline">
            <Icon name="search" size={13} />
            <input
              type="search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder={t("搜索仓库路径…")}
              aria-label={t("搜索仓库路径…")}
            />
          </div>
        ) : null}
      </div>
      {filtered.length === 0 ? (
        <EmptyState compact title={t("没有匹配的自动记忆仓库")} />
      ) : (
        <ul className="instruction-memory-list">
          {filtered.map((repo) => {
            const open = openRepo === repo.abs_path;
            return (
              <li
                key={repo.abs_path}
                className={open ? "instruction-memory-item is-open" : "instruction-memory-item"}
              >
                <button
                  type="button"
                  className="instruction-memory-head"
                  aria-expanded={open}
                  onClick={() =>
                    setOpenRepo((current) => (current === repo.abs_path ? null : repo.abs_path))
                  }
                >
                  <div className="instruction-memory-title">
                    <div className="instruction-memory-name">
                      <Icon
                        name="chevronRight"
                        size={14}
                        className={open ? "instruction-chevron is-open" : "instruction-chevron"}
                      />
                      <strong>{projectLabel(repo.repo)}</strong>
                    </div>
                    <span>{repo.repo}</span>
                  </div>
                  <div className="instruction-memory-meta">
                    <span>{t("{v0} 份文件", { v0: repo.files.length })}</span>
                    <span>{formatBytes(repo.byte_size)}</span>
                    <span>{formatClock(repo.modified_at)}</span>
                  </div>
                </button>
                {open ? (
                  <div className="instruction-memory-body">
                    {repo.files.map((file) => (
                      <article key={file.abs_path} className="instruction-memory-file">
                        <header>
                          <div className="instruction-memory-file-meta">
                            <strong>{file.name}</strong>
                            <span>{formatBytes(file.byte_size)}</span>
                            {file.name === "MEMORY.md" ? (
                              <em>{t("会话开始时注入开头")}</em>
                            ) : (
                              <em>{t("按需加载")}</em>
                            )}
                          </div>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => void copyMemory(file.content)}
                          >
                            <Icon name="copy" size={12} />
                            <span>{t("复制正文")}</span>
                          </Button>
                        </header>
                        <pre>{file.content}</pre>
                      </article>
                    ))}
                  </div>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
