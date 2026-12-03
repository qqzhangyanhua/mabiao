import type { RefObject } from "react";
import type { TrendMetric } from "../lib/trendMetric";
import { rememberTrendSessionReturn } from "../lib/trendSessionReturn";
import type { Filter, Grain } from "../types";
import { TrendBucketSessions } from "./TrendBucketSessions";
import { Button } from "./ui/Button";
import { SideDrawer, SideDrawerToolbar } from "./ui/SideDrawer";
import { t } from "../i18n/index";

const DRAWER_TITLE_ID = "trend-session-drawer-title";

export function TrendSessionDrawer({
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
  prevBucket,
  nextBucket,
  showBucketNav,
  showViewDay,
  onSelectBucket,
  onViewDay,
  onClose,
  onListState,
  onSettled,
  onOpenConversation,
  onError,
}: {
  panelRef: RefObject<HTMLDivElement | null>;
  grain: Grain;
  bucket: string;
  filter: Filter;
  revision: string;
  metric: TrendMetric;
  search: string;
  page: number;
  initialSearch: string;
  initialPage: number;
  prevBucket: string | null;
  nextBucket: string | null;
  showBucketNav: boolean;
  showViewDay: boolean;
  onSelectBucket: (bucket: string) => void;
  onViewDay: () => void;
  onClose: () => void;
  onListState: (state: { search: string; page: number }) => void;
  onSettled: () => void;
  onOpenConversation?: (session: { id: string; source: string }) => void;
  onError?: (error: unknown) => void;
}) {
  const headerActions = (
    <SideDrawerToolbar
      extra={
        showViewDay ? (
          <Button variant="text" onClick={onViewDay}>
            {t("查看当天")}</Button>
        ) : null
      }
      nav={
        showBucketNav
          ? {
              groupLabel: t("切换时段"),
              prevLabel: t("上一时段"),
              nextLabel: t("下一时段"),
              canPrev: prevBucket != null,
              canNext: nextBucket != null,
              onPrev: () => {
                if (prevBucket) {
                  onSelectBucket(prevBucket);
                }
              },
              onNext: () => {
                if (nextBucket) {
                  onSelectBucket(nextBucket);
                }
              },
            }
          : undefined
      }
      closeLabel={t("关闭时段会话")}
      onClose={onClose}
    />
  );

  return (
    <SideDrawer
      titleId={DRAWER_TITLE_ID}
      backdropClassName="trend-session-backdrop"
      backdropTestId="trend-session-backdrop"
      drawerClassName="trend-session-drawer"
      onClose={onClose}
    >
      <TrendBucketSessions
        titleId={DRAWER_TITLE_ID}
        bodyRef={panelRef}
        headerActions={headerActions}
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
    </SideDrawer>
  );
}
