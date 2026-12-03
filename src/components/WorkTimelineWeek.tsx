import { projectLabel, sourceLabel } from "../lib/format";
import { brandToneClass, resolveSourceIconId } from "../lib/sourceIcon";
import {
  DAY_MINUTES,
  dayStartIso,
  laneCount,
  layoutSegments,
  MIN_SEGMENT_MINUTES,
} from "../lib/workTimeline";
import type { WorkTimelineDto } from "../types";
import { t } from "../i18n/index";

const LANE_HEIGHT = 24;

export function WorkTimelineWeek({
  days,
  onSessionClick,
}: {
  days: WorkTimelineDto[];
  onSessionClick?: (session: { id: string; source: string }) => void;
}) {
  return (
    <div className="worktime-week" role="list" aria-label={t("近 7 天工作片段")}>
      {days.map((dto) => {
        const layout = layoutSegments(dto.segments, dayStartIso(dto.day), MIN_SEGMENT_MINUTES);
        const lanes = Math.max(1, laneCount(layout));
        return (
          <div className="worktime-week-row" role="listitem" key={dto.day}>
            <div className="worktime-week-label">{dto.day.slice(5)}</div>
            <div className="worktime-week-lanes" style={{ height: lanes * LANE_HEIGHT }}>
              {layout.map((item) => {
                const { segment } = item;
                const brand = resolveSourceIconId(segment.source);
                const tone = brand === "unknown" ? "tone-other" : brandToneClass(brand);
                const width = ((item.endMinutes - item.startMinutes) / DAY_MINUTES) * 100;
                return (
                  <button
                    key={`${segment.source}:${segment.session_id}`}
                    type="button"
                    className={`worktime-week-segment ${tone}`}
                    style={{
                      left: `${(item.startMinutes / DAY_MINUTES) * 100}%`,
                      width: `${width}%`,
                      top: item.lane * LANE_HEIGHT,
                      height: LANE_HEIGHT - 4,
                    }}
                    aria-label={`${dto.day} ${projectLabel(segment.project)} · ${sourceLabel(segment.source)}`}
                    onClick={() =>
                      onSessionClick?.({ id: segment.session_id, source: segment.source })
                    }
                  />
                );
              })}
            </div>
          </div>
        );
      })}
    </div>
  );
}
