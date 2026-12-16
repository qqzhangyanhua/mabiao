import type { ReactNode } from "react";
import { Spinner } from "./Spinner";
import { t } from "../i18n/index";

/**
 * 在保留旧数据可见的前提下，以顶部微光进度条 + 轻盈浮动胶囊呈现加载态，
 * 避免整屏灰暗遮罩打断阅读心流。
 */
export function LoadingOverlay({
  active,
  label = t("加载中…"),
  children,
  className,
}: {
  active: boolean;
  label?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={["loading-overlay-wrap", active ? "is-loading" : "", className]
        .filter(Boolean)
        .join(" ")}
    >
      {children}
      {active ? (
        <div className="loading-overlay" role="status" aria-live="polite">
          <div className="loading-progress-beam" aria-hidden="true" />
          <div className="loading-overlay-pill">
            <Spinner size={13} />
            <span>{label}</span>
          </div>
        </div>
      ) : null}
    </div>
  );
}
