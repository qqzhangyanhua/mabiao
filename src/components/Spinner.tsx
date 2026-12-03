import { t } from "../i18n/index";
export function Spinner({ size = 18, className }: { size?: number; className?: string }) {
  return (
    <span
      className={["spinner", className].filter(Boolean).join(" ")}
      style={{ width: size, height: size }}
      role="status"
      aria-label={t("加载中")}
    />
  );
}
