import { useState } from "react";
import { t } from "../i18n/index";
import { SessionCarryDialog } from "./SessionCarryDialog";
import { Button } from "./ui/Button";

const SUPPORTED_CARRY_SOURCES = new Set([
  "claude",
  "codex",
  "grok",
  "pi",
  "omp",
  "opencode",
  "qoder",
  "qoder_cn",
]);

export function isSessionCarrySource(source: string): boolean {
  return SUPPORTED_CARRY_SOURCES.has(source);
}

export function SessionCarryControl({
  source,
  sessionId,
  fileAvailable,
}: {
  source: string;
  sessionId: string;
  fileAvailable: boolean;
}) {
  const [open, setOpen] = useState(false);

  if (!isSessionCarrySource(source)) {
    return null;
  }

  return (
    <>
      <Button
        variant="text"
        disabled={!fileAvailable}
        title={fileAvailable ? undefined : t("原始会话文件当前不可用，无法流转")}
        onClick={() => setOpen(true)}
      >
        {t("在其他工具中继续")}
      </Button>
      {open ? (
        <SessionCarryDialog
          key={`${source}:${sessionId}`}
          source={source}
          sessionId={sessionId}
          onClose={() => setOpen(false)}
        />
      ) : null}
    </>
  );
}
