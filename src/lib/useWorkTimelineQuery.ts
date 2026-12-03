import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import type { WorkTimelineDto } from "../types";
import { humanStatus } from "./format";
import { anchorTimeline, weekDaysEnding, type TimelineSpan } from "./workTimelineWeek";

export type TimelineWeekPayload = {
  anchor: string;
  days: WorkTimelineDto[];
};

export function useWorkTimelineQuery(day: string, span: TimelineSpan, revision: number) {
  const [data, setData] = useState<WorkTimelineDto | null>(null);
  const [week, setWeek] = useState<TimelineWeekPayload | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const generationRef = useRef(0);

  useEffect(() => {
    const generation = ++generationRef.current;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- 发起请求前先置 loading
    setLoading(true);
    setError(null);
    const requested = span === "week" ? weekDaysEnding(day) : [day];
    Promise.all(
      requested.map((item) => invoke<WorkTimelineDto>("get_work_timeline", { day: item })),
    )
      .then((days) => {
        if (generation !== generationRef.current) {
          return;
        }
        setData(anchorTimeline(days, day));
        setWeek(span === "week" ? { anchor: day, days } : null);
      })
      .catch((err: unknown) => {
        if (generation === generationRef.current) {
          setError(humanStatus(err));
        }
      })
      .finally(() => {
        if (generation === generationRef.current) {
          setLoading(false);
        }
      });
  }, [day, span, revision]);

  return { data, week, loading, error };
}
