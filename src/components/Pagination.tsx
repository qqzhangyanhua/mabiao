import { Icon } from "../icons";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function Pagination({
  page,
  pageCount,
  totalCount,
  onPageChange,
}: {
  page: number;
  pageCount: number;
  totalCount: number;
  onPageChange: (page: number) => void;
}) {
  if (pageCount <= 1) {
    return null;
  }
  return (
    <nav className="pagination" aria-label={t("分页")}>
      <span className="pagination-total">{t("共")} {totalCount} {t("条")}</span>
      <div className="pagination-controls">
        <Button
          className="pagination-btn"
          disabled={page <= 1}
          onClick={() => onPageChange(page - 1)}
          aria-label={t("上一页")}
        >
          <Icon name="chevron" size={13} />
          {t("上一页")}</Button>
        <span className="pagination-info" aria-current="page">
          {t("第 {page} / {total} 页", { page, total: pageCount })}</span>
        <Button
          className="pagination-btn"
          disabled={page >= pageCount}
          onClick={() => onPageChange(page + 1)}
          aria-label={t("下一页")}
        >
          {t("下一页")}<Icon name="chevron" size={13} className="flip" />
        </Button>
      </div>
    </nav>
  );
}
