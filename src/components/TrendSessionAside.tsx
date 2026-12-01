import type { RefObject } from "react";
import { Icon } from "../icons";
import type { TrendMetric } from "../lib/trendMetric";
import { rememberTrendSessionReturn } from "../lib/trendSessionReturn";
import type { Filter, Grain } from "../types";
import { TrendBucketSessions } from "./TrendBucketSessions";
import { Button } from "./ui/Button";

export function TrendSessionAside({
  panelRef,
  grain,
  bucket,
  filter,
  revision,
  metric,
  search,
  page,
  initialSearch,
  initialPage,
  showViewDay,
  onViewDay,
  onClose,
  onListState,
  onSettled,
  onOpenConversation,
  onError,
}: {
  panelRef: RefObject<HTMLElement | null>;
  grain: Grain;
  bucket: string;
  filter: Filter;
  revision: string;
  metric: TrendMetric;
  search: string;
  page: number;
  initialSearch: string;
  initialPage: number;
  showViewDay: boolean;
  onViewDay: () => void;
  onClose: () => void;
  onListState: (state: { search: string; page: number }) => void;
  onSettled: () => void;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  return (
    <aside ref={panelRef} className="trend-session-panel" aria-label="时段本机会话">
      <div className="trend-session-toolbar">
        {showViewDay ? (
          <Button variant="text" onClick={onViewDay}>
            查看当天
          </Button>
        ) : null}
        <Button variant="icon" aria-label="关闭时段会话" onClick={onClose}>
          <Icon name="close" size={14} />
        </Button>
      </div>
      <TrendBucketSessions
        filter={filter}
        grain={grain}
        bucket={bucket}
        revision={revision}
        initialSearch={initialSearch}
        initialPage={initialPage}
        onListState={onListState}
        onSettled={onSettled}
        onOpenConversation={(session) => {
          rememberTrendSessionReturn({
            metric,
            bucket,
            search,
            page,
            scrollTop: panelRef.current?.scrollTop ?? 0,
          });
          onOpenConversation?.(session);
        }}
        onError={onError}
      />
    </aside>
  );
}
