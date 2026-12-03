import { Icon } from "../icons";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function RangeBackButton({
  disabled,
  onClick,
}: {
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <Button
      variant="text"
      className="range-back-btn"
      disabled={disabled}
      onClick={onClick}
      title={t("返回上一级时间范围")}
      aria-label={t("返回上一级时间范围")}
    >
      <Icon name="chevron" size={14} />
      {t("返回上一级")}</Button>
  );
}
