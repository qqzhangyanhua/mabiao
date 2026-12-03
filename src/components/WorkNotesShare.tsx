import { invoke } from "@tauri-apps/api/core";
import { exportImage } from "../lib/exportFile";
import { useRef, useState } from "react";
import { Icon } from "../icons";
import { copyReportImage } from "../lib/copyReportImage";
import { humanStatus } from "../lib/format";
import { toWorkNotesPosterViewModel } from "../lib/workNotesPoster";
import {
  loadWorkNotesPosterPreference,
  saveWorkNotesPosterPreference,
} from "../lib/workNotesPosterPreference";
import { workNotesMarkdown, workNotesPlainText } from "../lib/workNotesCopy";
import { capturePoster } from "../report/capturePoster";
import type { WorkNotesDto } from "../types";
import { WorkNotesPoster } from "../workNotes/WorkNotesPoster";
import type { WorkNotesPosterStyleId } from "../workNotes/posterStyleRegistry";
import { ReportPreviewFrame } from "./ReportPreviewFrame";
import { WorkNotesPosterStyles } from "./WorkNotesPosterStyles";
import { Button } from "./ui/Button";
import { Segmented } from "./ui/Segmented";
import { t } from "../i18n/index";

type CopyStatus = { tone: "ok" | "error"; text: string };
export type WorkNotesViewMode = "fit" | "scroll";

const VIEW_MODE_OPTIONS = [
  { value: "fit" as const, label: "适应全貌" },
  { value: "scroll" as const, label: "100% 阅读" },
];

export function WorkNotesShare({ dto }: { dto: WorkNotesDto }) {
  const posterRef = useRef<HTMLElement>(null);
  const copyRun = useRef(0);
  const copyingRef = useRef(false);
  const [styleId, setStyleId] = useState<WorkNotesPosterStyleId>(
    () => loadWorkNotesPosterPreference().posterStyleId,
  );
  const [viewMode, setViewMode] = useState<WorkNotesViewMode>("fit");
  const [imageAction, setImageAction] = useState<"copy" | "save" | null>(null);
  const copying = imageAction !== null;
  const [copyStatus, setCopyStatus] = useState<CopyStatus | null>(null);
  const [textCopyStatus, setTextCopyStatus] = useState<CopyStatus | null>(null);
  const poster = toWorkNotesPosterViewModel(dto);

  if (!poster) {
    return null;
  }

  function selectStyle(nextStyleId: WorkNotesPosterStyleId) {
    if (copyingRef.current) {
      return;
    }
    setStyleId(nextStyleId);
    setCopyStatus(null);
    saveWorkNotesPosterPreference({ posterStyleId: nextStyleId });
  }

  async function sharePoster(save = false) {
    const node = posterRef.current;
    if (!node) {
      setCopyStatus({ tone: "error", text: t("找不到海报节点") });
      return;
    }
    if (copyingRef.current) {
      return;
    }
    copyingRef.current = true;
    const run = ++copyRun.current;
    setImageAction(save ? "save" : "copy");
    setCopyStatus(null);
    try {
      const dataUrl = await capturePoster(node);
      if (run !== copyRun.current) {
        return;
      }
      if (save) {
        if (await exportImage(t("工作纪要-{v0}.png", { v0: dto.start_date }), dataUrl)) {
          setCopyStatus({ tone: "ok", text: t("已保存 PNG") });
        }
        return;
      }
      await copyReportImage(dataUrl);
      if (run !== copyRun.current) {
        return;
      }
      setCopyStatus({ tone: "ok", text: t("已复制图片") });
      window.setTimeout(() => {
        setCopyStatus((prev) => (prev?.tone === "ok" ? null : prev));
      }, 2500);
    } catch (caught: unknown) {
      if (run !== copyRun.current) {
        return;
      }
      setCopyStatus({ tone: "error", text: humanStatus(caught) });
    } finally {
      if (run === copyRun.current) {
        copyingRef.current = false;
        setImageAction(null);
      }
    }
  }

  async function shareText(save = false) {
    try {
      if (save) {
        if (await invoke<boolean>("export_markdown", {
          defaultName: t("工作纪要-{v0}.md", { v0: dto.start_date }),
          content: workNotesMarkdown(dto),
        })) {
          setTextCopyStatus({ tone: "ok", text: t("已导出 Markdown") });
        }
        return;
      }
      const text = workNotesPlainText(dto);
      await navigator.clipboard.writeText(text);
      setTextCopyStatus({ tone: "ok", text: t("已复制文字") });
      window.setTimeout(() => {
        setTextCopyStatus((prev) => (prev?.tone === "ok" ? null : prev));
      }, 2500);
    } catch (caught: unknown) {
      setTextCopyStatus({ tone: "error", text: humanStatus(caught) });
    }
  }

  return (
    <div className="work-notes-share">
      <div className="work-notes-share-bar">
        <WorkNotesPosterStyles
          selectedStyleId={styleId}
          disabled={copying}
          onSelect={selectStyle}
        />
        <div className="work-notes-share-bar-actions">
          <Segmented
            value={viewMode}
            options={VIEW_MODE_OPTIONS}
            ariaLabel={t("纪要展示模式")}
            onChange={setViewMode}
          />
          <div className="work-notes-copy">
            <Button
              variant="accent"
              disabled={copying}
              onClick={() => {
                if (copyingRef.current) {
                  return;
                }
                void sharePoster();
              }}
            >
              <Icon name="copy" size={14} />
              {imageAction === "copy" ? t("正在复制…") : t("复制图片")}
            </Button>
            <Button disabled={copying} onClick={() => void sharePoster(true)}>{imageAction === "save" ? t("正在保存…") : t("另存 PNG")}</Button>
            {copyStatus ? (
              <p className={`work-notes-copy-status is-${copyStatus.tone}`} role={copyStatus.tone === "error" ? "alert" : "status"}>
                {copyStatus.text}
              </p>
            ) : null}
          </div>
          <div className="work-notes-copy">
            <Button
              onClick={() => {
                void shareText();
              }}
            >
              <Icon
                name={textCopyStatus?.tone === "ok" ? "check" : "copy"}
                size={14}
              />
              {t("复制文字")}</Button>
            <Button onClick={() => void shareText(true)}>{t("导出 Markdown")}</Button>
            {textCopyStatus ? (
              <p className={`work-notes-copy-status is-${textCopyStatus.tone}`} role={textCopyStatus.tone === "error" ? "alert" : "status"}>
                {textCopyStatus.text}
              </p>
            ) : null}
          </div>
        </div>
      </div>
      <div className={`work-notes-preview is-${viewMode}`}>
        {viewMode === "fit" ? (
          <ReportPreviewFrame>
            <WorkNotesPoster data={poster} posterRef={posterRef} styleId={styleId} />
          </ReportPreviewFrame>
        ) : (
          <div className="work-notes-scroll-stage">
            <WorkNotesPoster data={poster} posterRef={posterRef} styleId={styleId} />
          </div>
        )}
      </div>
    </div>
  );
}
