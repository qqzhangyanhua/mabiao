import { Icon, type IconName } from "../icons";
import type { OnboardingChecklistItem, OnboardingChecklistTone } from "../lib/onboardingChecklist";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

function toneIcon(tone: OnboardingChecklistTone): IconName {
  if (tone === "ok") {
    return "check";
  }
  if (tone === "warn") {
    return "alertTriangle";
  }
  return "clock";
}

export function OverviewOnboardingCard({
  items,
  onOpenAnchor,
  onDismiss,
}: {
  items: readonly OnboardingChecklistItem[];
  onOpenAnchor: (anchor: string) => void;
  onDismiss?: () => void;
}) {
  return (
    <article className="panel overview-onboarding-card" aria-label={t("快速上手检查")}>
      <div className="overview-onboarding-head">
        <div className="overview-onboarding-title-wrap">
          <strong className="overview-onboarding-title">{t("快速上手检查")}</strong>
          <span className="overview-onboarding-sub">
            {t("核对来源扫描、官方额度与费用定价状态，随时可在命令面板重新显示")}</span>
        </div>
        {onDismiss ? (
          <Button variant="text" className="overview-onboarding-dismiss" onClick={onDismiss}>
            {t("不再提示")}</Button>
        ) : null}
      </div>
      <ul className="overview-onboarding-list">
        {items.map((item) => (
          <li key={item.id} className={`overview-onboarding-row is-${item.tone}`}>
            <span className={`overview-onboarding-status is-${item.tone}`} aria-hidden="true">
              <Icon name={toneIcon(item.tone)} size={13} />
            </span>
            <span className="overview-onboarding-label">{t(item.label)}</span>
            <span className="overview-onboarding-summary">{item.summary}</span>
            <Button
              size="sm"
              variant={item.tone === "warn" ? "accent" : "ghost"}
              className="overview-onboarding-action"
              onClick={() => onOpenAnchor(item.anchor)}
            >
              {item.actionLabel}
            </Button>
          </li>
        ))}
      </ul>
    </article>
  );
}
