import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  ReportDto,
  ReportNarrativeDto,
  ReportSemanticDto,
  ReportSemanticProgressDto,
} from "../types";
import type { ReportPeriodQuery } from "../components/ReportPeriodControls";
import { humanStatus } from "../lib/format";
import { reportPeriodPayload } from "../lib/reportPeriod";

export function useReportData(query: ReportPeriodQuery) {
  const [loadedReport, setLoadedReport] = useState<{
    query: ReportPeriodQuery;
    dto: ReportDto;
  } | null>(null);
  const reportDto = loadedReport?.dto ?? null;
  const [reportError, setReportError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [semanticProgress, setSemanticProgress] = useState<ReportSemanticProgressDto | null>(null);
  const [semanticDto, setSemanticDto] = useState<ReportSemanticDto | null>(null);
  const [narrativeDto, setNarrativeDto] = useState<ReportNarrativeDto | null>(null);
  const [narrativeEnabled, setNarrativeEnabled] = useState(false);
  useEffect(() => {
    let cancelled = false;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- 切周期时先置 loading，避免沿用上一周期海报
    setLoading(true);
    setReportError(null);
    setSemanticProgress(null);
    setSemanticDto(null);
    setNarrativeDto(null);
    setNarrativeEnabled(false);
    void invoke<ReportDto>("get_report", {
      period: reportPeriodPayload(
        query.kind,
        query.offset,
        query.customFrom,
        query.customTo,
        query.includeCurrent,
      ),
    })
      .then((next) => {
        if (!cancelled) {
          setLoadedReport({ query, dto: next });
        }
      })
      .catch((caught: unknown) => {
        if (!cancelled) {
          setReportError(humanStatus(caught));
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [query]);

  // Stage 2 独立异步对话语义分析：仅在当前周期的 Stage 1 返回有数据后后台启动与轮询，绝不阻塞 Stage 1 首屏秒开。
  useEffect(() => {
    if (
      loading ||
      reportError ||
      !loadedReport ||
      loadedReport.query !== query ||
      !loadedReport.dto.has_data
    ) {
      return;
    }
    let cancelled = false;
    let inFlight = false;
    let pollTimer: number | null = null;
    const period = reportPeriodPayload(
      query.kind,
      query.offset,
      query.customFrom,
      query.customTo,
      query.includeCurrent,
    );

    const schedulePoll = (expectedRunId: number) => {
      if (cancelled) {
        return;
      }
      pollTimer = window.setTimeout(() => {
        void invoke<ReportSemanticProgressDto>("get_report_semantic_progress")
          .then((progress) => {
            if (cancelled || progress.run_id !== expectedRunId) {
              return;
            }
            setSemanticProgress(progress);
            if (progress.status === "done" && progress.result) {
              inFlight = false;
              setSemanticDto(progress.result);
              return;
            }
            if (progress.status === "running") {
              schedulePoll(expectedRunId);
            } else {
              inFlight = false;
            }
          })
          .catch(() => {
            inFlight = false;
            // Stage 2 轮询异常静默降级，不干扰 Stage 1 报告浏览。
          });
      }, 220);
    };

    void invoke<ReportSemanticProgressDto>("start_report_semantic", { period })
      .then((initial) => {
        if (cancelled) {
          return;
        }
        setSemanticProgress(initial);
        if (initial.status === "done" && initial.result) {
          inFlight = false;
          setSemanticDto(initial.result);
          return;
        }
        if (initial.status === "running") {
          inFlight = true;
          schedulePoll(initial.run_id);
        }
      })
      .catch(() => {
        inFlight = false;
        // Stage 2 启动失败不阻塞 Stage 1。
      });

    return () => {
      cancelled = true;
      if (pollTimer !== null) {
        window.clearTimeout(pollTimer);
      }
      if (inFlight) {
        void invoke("cancel_report_semantic").catch(() => undefined);
      }
    };
  }, [loadedReport, loading, query, reportError]);

  return {
    reportDto,
    loading,
    reportError,
    semanticProgress,
    semanticDto,
    narrativeDto,
    setNarrativeDto,
    narrativeEnabled,
    setNarrativeEnabled,
  };
}
