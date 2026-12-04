import { useState } from "react";
import { Icon } from "../icons";
import { appCopy } from "../lib/appCopy";
import { quotaBarTone } from "../lib/quotaAccountCards";
import { shownQuotaPercent } from "../lib/quotaPace";
import {
  quotaSummarySectionId,
  type QuotaSummary,
  type QuotaSummaryKind,
  type QuotaSummarySegment,
  type QuotaSummarySurface,
} from "../lib/quotaSummary";
import { readSectionOpen, writeSectionOpen } from "../lib/sectionCollapse";
import { t } from "../i18n/index";
import { useQuotaDisplayMode } from "./QuotaDisplayMode";
import { Button } from "./ui/Button";

export function QuotaSummaryBar({
  summary,
  surface,
  className,
}: {
  summary: QuotaSummary;
  surface: QuotaSummarySurface;
  className?: string;
}) {
  const mode = useQuotaDisplayMode();
  const sectionId = quotaSummarySectionId(surface, summary.provider);
  const [open, setOpen] = useState(() => readSectionOpen(sectionId, true));

  function toggle() {
    setOpen((prev) => {
      const next = !prev;
      writeSectionOpen(sectionId, next);
      return next;
    });
  }

  return (
    <div
      className={["quota-summary", open ? "is-open" : "is-collapsed", className]
        .filter(Boolean)
        .join(" ")}
      data-quota-summary={summary.provider}
    >
      <div className="quota-summary-head">
        <span className="quota-summary-count">
          {t("已汇总 {v0} / {v1} 账号", { v0: summary.included, v1: summary.total })}
        </span>
        <Button
          variant="icon"
          aria-expanded={open}
          aria-label={open ? t("收起多账号汇总") : t("展开多账号汇总")}
          title={open ? t("收起") : t("展开")}
          onClick={toggle}
        >
          <Icon name="chevron" size={13} className="quota-summary-caret" />
        </Button>
      </div>
      {open ? (
        <div className="quota-summary-kinds">
          {summary.kinds.map((kind) => (
            <div className="quota-summary-kind" data-window-kind={kind.kind} key={kind.kind}>
              <span className="quota-summary-kind-label">{appCopy(kind.label)}</span>
              <div className="quota-summary-segments">
                {kind.segments.map((segment) => (
                  <SummarySegment
                    key={segment.accountKey}
                    kind={kind}
                    segment={segment}
                    mode={mode}
                  />
                ))}
              </div>
            </div>
          ))}
        </div>
      ) : null}
    </div>
  );
}

function SummarySegment({
  kind,
  segment,
  mode,
}: {
  kind: QuotaSummaryKind;
  segment: QuotaSummarySegment;
  mode: "used" | "remaining";
}) {
  const tone = quotaBarTone(segment.usedPercent);
  const shown = Math.min(100, Math.max(0, shownQuotaPercent(segment.usedPercent, mode)));
  const text =
    mode === "remaining" ? t("剩 {v0}%", { v0: shown.toFixed(0) }) : `${shown.toFixed(0)}%`;
  const title = segment.stale
    ? t("{v0} · {v1} · {v2} · 已过期", {
        v0: segment.accountLabel,
        v1: appCopy(kind.label),
        v2: text,
      })
    : t("{v0} · {v1} · {v2}", {
        v0: segment.accountLabel,
        v1: appCopy(kind.label),
        v2: text,
      });
  return (
    <div
      className={segment.stale ? "quota-summary-segment is-stale" : "quota-summary-segment"}
      title={title}
      style={{ flex: "1 1 0" }}
    >
      <span className={`quota-summary-pct tone-${tone}`}>{text}</span>
      <div className="quota-summary-track" aria-hidden="true">
        <i className={`tone-${tone}`} style={{ width: `${shown}%` }} />
      </div>
    </div>
  );
}
