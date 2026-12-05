import type { ConversationCatalogProgressDto, IngestReport, UsageIngestProgressDto } from "../types";
import { t } from "../i18n/index";
import { sourceLabel } from "./format";

export function usageRunningStatus(label: string): string {
  return t("{v0}中…", { v0: t(label) });
}

export function usageProgressStatus(label: string, progress: UsageIngestProgressDto): string {
  if (progress.source === null) {
    return t("正在更新用量统计…");
  }
  return t("{v0}中… {v1}/{v2} · {v3}", {
    v0: t(label),
    v1: progress.done + 1,
    v2: progress.total,
    v3: sourceLabel(progress.source),
  });
}

function usageDoneKey(label: string, partial: boolean): string {
  if (label === "刷新") {
    return partial
      ? "刷新部分完成：解析 {v0}，跳过 {v1}，写入 {v2}{v3}{v4}{v5}"
      : "刷新完成：解析 {v0}，跳过 {v1}，写入 {v2}{v3}{v4}{v5}";
  }
  return partial
    ? "启动摄取部分完成：解析 {v0}，跳过 {v1}，写入 {v2}{v3}{v4}{v5}"
    : "启动摄取完成：解析 {v0}，跳过 {v1}，写入 {v2}{v3}{v4}{v5}";
}

export function usageStageStatus(label: string, report: IngestReport): string {
  const issue = report.files_failed > 0 ? t("，失败 {v0}", { v0: report.files_failed }) : "";
  const removed = report.records_removed > 0 ? t("，清理 {v0}", { v0: report.records_removed }) : "";
  const archived = report.records_archived > 0 ? t("，归档 {v0}", { v0: report.records_archived }) : "";
  return t(usageDoneKey(label, report.partial_success), {
    v0: report.files_parsed,
    v1: report.files_skipped,
    v2: report.records_written,
    v3: archived,
    v4: removed,
    v5: issue,
  });
}

export function ingestFailureStatus(label: string, reason: string): string {
  return t("{v0}失败：{v1}", { v0: t(label), v1: reason });
}

export function cacheRebuildRunningStatus(source: string | null): string {
  return source ? t("{v0}缓存重建中…", { v0: `${source} ` }) : t("全部缓存重建中…");
}

export function cacheRebuildDoneStatus(report: IngestReport): string {
  const archived = report.records_archived > 0 ? t("，归档 {v0}", { v0: report.records_archived }) : "";
  const key = report.partial_success
    ? "缓存重建部分完成：写入 {v0}{v1}，清理 {v2}，失败 {v3}"
    : "缓存重建完成：写入 {v0}{v1}，清理 {v2}，失败 {v3}";
  return t(key, {
    v0: report.records_written,
    v1: archived,
    v2: report.records_removed,
    v3: report.files_failed,
  });
}

export function cacheRebuildFailedStatus(reason: string): string {
  return t("缓存重建失败：{v0}", { v0: reason });
}

export function purgeRunningStatus(source: string | null): string {
  return source ? t("正在清理{v0}已归档记录…", { v0: `${source} ` }) : t("正在清理全部已归档记录…");
}

export function isCatalogSyncing(progress: ConversationCatalogProgressDto | null): boolean {
  return progress !== null && !progress.finished;
}

const PROGRESS_MARKS = ["对话目录同步中", "Syncing conversation catalog"];
const ISSUE_MARKS = ["对话目录保留", "Conversation catalog kept"];

export function catalogProgressStatus(progress: ConversationCatalogProgressDto): string {
  return t("对话目录同步中 {v0}/{v1}", { v0: progress.done, v1: progress.total });
}

export function catalogFinishedStatus(baseStatus: string, issueCount: number): string {
  if (issueCount <= 0) {
    return baseStatus;
  }
  const suffix = t("对话目录保留 {v0} 项问题", { v0: issueCount });
  return baseStatus ? t("{v0}，{v1}", { v0: baseStatus, v1: suffix }) : suffix;
}

export function catalogStatus(
  progress: ConversationCatalogProgressDto,
  baseStatus: string,
): string {
  return progress.finished
    ? catalogFinishedStatus(baseStatus, progress.issue_count)
    : catalogProgressStatus(progress);
}

/** 用量阶段文案加上目前已知的目录阶段状态；还没收到过目录事件时就是用量文案本身。 */
export function composeStatus(
  usageStatus: string,
  progress: ConversationCatalogProgressDto | null,
): string {
  return progress ? catalogStatus(progress, usageStatus) : usageStatus;
}

/**
 * 当前状态栏文案是不是目录阶段自己写的（或还是用量阶段的结果）。
 * 不是的话说明别处写了更新的状态（重建、保存、报错……），目录事件不应覆盖它。
 */
export function isCatalogManagedStatus(current: string, usageStatus: string): boolean {
  if (PROGRESS_MARKS.some((mark) => current.startsWith(mark)) || ISSUE_MARKS.some((mark) => current.startsWith(mark))) {
    return true;
  }
  if (usageStatus === "") {
    return false;
  }
  if (current === usageStatus) {
    return true;
  }
  return ISSUE_MARKS.some(
    (mark) => current.startsWith(`${usageStatus}，${mark}`) || current.startsWith(`${usageStatus}, ${mark}`),
  );
}
