import { useState, type MouseEvent } from "react";
import { Icon } from "../icons";
import { formatTokensPerSecond, formatTtft, RESPONSE_TIMING_HEADER_HINT } from "../lib/format";
import { speedDashTitle } from "../lib/speedAbsent";
import type { ResponseTiming, SortDir } from "../types";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

export function ResponseTimingHeaders({ averaged = false }: { averaged?: boolean }) {
  const hint = averaged
    ? t("会话内有有效估算的调用取平均值，缺少对应数据时显示 —")
    : t(RESPONSE_TIMING_HEADER_HINT);
  return (
    <>
      <th scope="col" className="timing-col-head" title={hint}>
        {t("速度")}</th>
      <th scope="col" className="timing-col-head" title={hint}>
        {t("首字")}</th>
    </>
  );
}

export function ResponseTimingCells({ timing }: { timing: ResponseTiming }) {
  const speed = formatTokensPerSecond(timing.tokens_per_second);
  return (
    <>
      <td
        className="timing-col"
        title={speedDashTitle(speed, timing.tokens_per_second, timing.speed_absent_reason)}
      >
        {speed}
      </td>
      <td className="timing-col">{formatTtft(timing.ttft_ms)}</td>
    </>
  );
}

export function SortArrow({ active, dir }: { active: boolean; dir: SortDir }) {
  return (
    <Icon
      name="chevron"
      size={11}
      className={
        active ? (dir === "asc" ? "sort-arrow asc" : "sort-arrow desc") : "sort-arrow idle"
      }
    />
  );
}

export function SortButton({
  active,
  dir,
  onClick,
}: {
  active: boolean;
  dir: SortDir;
  onClick: () => void;
}) {
  return (
    <button type="button" className="sort-th" onClick={onClick} aria-label={t("排序")}>
      <SortArrow active={active} dir={dir} />
    </button>
  );
}

export function SessionIdCell({ sessionId }: { sessionId: string }) {
  const [copied, setCopied] = useState(false);

  async function copyId(event: MouseEvent<HTMLButtonElement>) {
    event.stopPropagation();
    try {
      await navigator.clipboard.writeText(sessionId);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(false);
    }
  }

  return (
    <div className="session-id-cell">
      <span className="mono" title={sessionId}>
        {sessionId}
      </span>
      <Button
        variant="icon"
        className={copied ? "table-icon-btn is-copied" : "table-icon-btn"}
        onClick={copyId}
        title={copied ? t("已复制") : t("复制会话 ID")}
        aria-label={copied ? t("已复制会话 ID") : t("复制会话 ID")}
      >
        <Icon name={copied ? "check" : "copy"} size={12} />
      </Button>
    </div>
  );
}
