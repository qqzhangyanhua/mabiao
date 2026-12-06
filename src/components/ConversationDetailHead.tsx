import { useDismissible } from "../hooks/useDismissible";
import { Icon } from "../icons";
import {
  capabilityLabel,
  conversationSourceLabel,
  conversationDetailSummary,
  conversationFileUnavailableLabel,
  conversationStatusLabel,
  conversationWorkNotesSummaries,
  workNotesGeneratedLabel,
} from "../lib/conversationDisplay";
import { formatClock, projectLabel } from "../lib/format";
import { workNotesEngineLabel } from "../lib/workNotesPreference";
import { CollapsibleSection } from "./CollapsibleSection";
import { SessionCarryControl } from "./SessionCarryControl";
import { SessionResumeCommand } from "./SessionResumeCommand";
import { SourceLabel } from "./SourceIcon";
import { Spinner } from "./Spinner";
import type { ConversationDetailHeadProps } from "./type";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

const META_SECTION_ID = "conversation-detail";

export function ConversationDetailHead({
  session,
  fileAvailable,
  breadcrumb,
  parentAvailable,
  exportFormat,
  exportStatus,
  exportError,
  exportDisabled,
  rawExportUnavailable,
  resume,
  onBack,
  onExport,
  onSummarize,
  onViewSummary,
}: ConversationDetailHeadProps) {
  const exporting = exportFormat !== null;
  const exportingMarkdown = exportFormat === "markdown" || exportFormat === "markdown_messages";
  const cannotExport = exporting || exportDisabled;
  const { open: markdownMenuOpen, setOpen: setMarkdownMenuOpen, rootRef: markdownMenuRef } =
    useDismissible(false);
  const workNotesSummaries = conversationWorkNotesSummaries(session);
  const project = session.canonical_project?.trim() || session.project;
  const worktree = project !== session.project ? session.project : "";

  function chooseMarkdownExport(format: "markdown" | "markdown_messages") {
    setMarkdownMenuOpen(false);
    onExport(format);
  }

  return (
    <section className="panel conversation-detail-head">
      <div className="conversation-detail-actions">
        <div className="conversation-detail-navigation">
          <Button onClick={onBack} size="sm">
            <Icon name="chevron" size={13} />
            {parentAvailable ? t("返回父会话") : t("返回目录")}
          </Button>
          {breadcrumb ? <span className="conversation-breadcrumb">{breadcrumb}</span> : null}
          <div className="conversation-detail-statuses">
            <span className={`conversation-status status-${session.support_status}`}>
              {conversationStatusLabel(session.support_status)}
            </span>
            {session.generated_by_work_notes ? (
              <span className="conversation-status status-generated">
                {workNotesGeneratedLabel()}
              </span>
            ) : null}
            {fileAvailable ? null : (
              <span className="conversation-file-unavailable">
                <Icon name="alertTriangle" size={12} />
                {conversationFileUnavailableLabel(session.source)}
              </span>
            )}
          </div>
        </div>
        <div className="conversation-export-wrap">
          <div className="conversation-export-actions">
            {workNotesSummaries.length > 0 ? (
              <Button variant="text" onClick={onViewSummary}>
                {t("查看摘要")}</Button>
            ) : null}
            {session.generated_by_work_notes ? null : (
              <Button variant="text" onClick={onSummarize}>
                {t("生成摘要")}</Button>
            )}
            <SessionCarryControl
              source={session.source}
              sessionId={session.session_id}
              fileAvailable={fileAvailable}
            />
            <span className="conversation-export-actions" aria-label={t("导出会话")}>
              <Icon name="download" size={14} />
              <div className="conversation-export-menu-wrap" ref={markdownMenuRef}>
                <Button
                  variant="text"
                  aria-haspopup="menu"
                  aria-expanded={markdownMenuOpen}
                  onClick={() => setMarkdownMenuOpen((open) => !open)}
                  disabled={cannotExport}
                >
                  {exportingMarkdown ? <Spinner size={12} /> : null}
                  <span>Markdown</span>
                  <Icon
                    name="chevron"
                    size={11}
                    className={
                      markdownMenuOpen
                        ? "conversation-export-caret is-open"
                        : "conversation-export-caret"
                    }
                  />
                </Button>
                {markdownMenuOpen ? (
                  <div
                    className="conversation-export-menu"
                    role="menu"
                    aria-label={t("导出 Markdown 档位")}
                  >
                    <button
                      type="button"
                      role="menuitem"
                      className="conversation-export-menu-item"
                      onClick={() => chooseMarkdownExport("markdown")}
                    >
                      <strong>{t("完整事件")}</strong>
                      <span>{t("思考、工具调用与工具结果折叠进 details")}</span>
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="conversation-export-menu-item"
                      onClick={() => chooseMarkdownExport("markdown_messages")}
                    >
                      <strong>{t("仅对话消息")}</strong>
                      <span>{t("仅保留人类提问与助手回复正文")}</span>
                    </button>
                  </div>
                ) : null}
              </div>
              <span title={rawExportUnavailable ?? undefined} aria-label={rawExportUnavailable ?? undefined}
                tabIndex={rawExportUnavailable ? 0 : undefined}>
                <Button variant="text" onClick={() => onExport("json")} disabled={cannotExport || Boolean(rawExportUnavailable)}>
                  {exportFormat === "json" ? <Spinner size={12} /> : null}
                  {t("原始文件")}</Button>
              </span>
            </span>
          </div>
          <span
            className={
              exportError ? "conversation-export-status is-error" : "conversation-export-status"
            }
            role={exportError ? "alert" : "status"}
            aria-live={exportError ? "assertive" : "polite"}
          >
            {exportStatus}
          </span>
        </div>
      </div>
      {workNotesSummaries.length > 0 ? (
        <div className="conversation-work-notes-summary">
          <h3>{t("工作纪要摘要")}</h3>
          {workNotesSummaries.map((item) => (
            <div
              className="conversation-work-notes-item"
              key={`${item.engine}:${item.model}:${item.created_at}`}
            >
              <p>{item.summary}</p>
              <span>
                {workNotesEngineLabel(item.engine)}
                {item.model.trim() ? ` · ${item.model}` : ""}
              </span>
            </div>
          ))}
        </div>
      ) : null}
      <CollapsibleSection
        sectionId={META_SECTION_ID}
        title={session.title}
        defaultOpen={false}
        className="conversation-detail-meta-section"
        extra={
          <SourceLabel
            source={session.source}
            fallback={conversationSourceLabel(session.source)}
            size={14}
          />
        }
        collapsedSummary={conversationDetailSummary(session)}
      >
        <dl className="conversation-meta">
          <div>
            <dt>{t("会话 ID")}</dt>
            <dd className="mono" title={session.session_id}>
              {session.session_id}
            </dd>
          </div>
          <div>
            <dt>{t("项目")}</dt>
            <dd title={project}>{projectLabel(project)}</dd>
          </div>
          {worktree ? (
            <div>
              <dt>{t("工作树")}</dt>
              <dd title={worktree}>{worktree}</dd>
            </div>
          ) : null}
          <div>
            <dt>{t("模型")}</dt>
            <dd>{session.model || t("未标注")}</dd>
          </div>
          <div>
            <dt>{t("开始时间")}</dt>
            <dd>{formatClock(session.started_at)}</dd>
          </div>
          <div>
            <dt>{t("结束时间")}</dt>
            <dd>{formatClock(session.ended_at)}</dd>
          </div>
          <div>
            <dt>{t("可用能力")}</dt>
            <dd>
              {session.capabilities.length > 0
                ? session.capabilities.map(capabilityLabel).join(t("、"))
                : t("仅元数据")}
            </dd>
          </div>
          <div className="conversation-source-file">
            <dt>{t("原始文件")}</dt>
            <dd className="mono conversation-source-files">
              {session.source_files.map((sourceFile) => (
                <span key={sourceFile}>{sourceFile}</span>
              ))}
            </dd>
          </div>
        </dl>
        <SessionResumeCommand
          source={session.source}
          sessionId={session.session_id}
          cwd={session.project}
          resume={resume}
        />
      </CollapsibleSection>
    </section>
  );
}
