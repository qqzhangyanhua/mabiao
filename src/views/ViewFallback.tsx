import { EmptyState } from "../components/EmptyState";
import { LoadingOverlay } from "../components/LoadingOverlay";
import { t } from "../i18n/index";

export function ViewFallback() {
  return (
    <LoadingOverlay active className="panel partition">
      <EmptyState icon="overview" title={t("正在加载页面…")} />
    </LoadingOverlay>
  );
}
