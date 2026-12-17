import { useState } from "react";
import { useDismissible } from "../hooks/useDismissible";
import { Icon } from "../icons";
import {
  capabilityLabel,
  conversationDetailSummary,
  conversationFileUnavailableLabel,
  conversationSourceLabel,
  conversationStatusLabel,
  conversationWorkNotesSnippet,
  conversationWorkNotesSummaries,
  workNotesGeneratedLabel,
} from "../lib/conversationDisplay";
import { formatClock, formatCompact, formatUsd, projectLabel } from "../lib/format";
import { displayedTokens } from "../lib/tokenDisplayBasis";
import { workNotesEngineLabel } from "../lib/workNotesPreference";
import { SessionCarryControl } from "./SessionCarryControl";
import { SessionResumeCommand } from "./SessionResumeCommand";
import { SourceIcon, SourceLabel } from "./SourceIcon";
import { Spinner } from "./Spinner";
import { useTokenDisplayBasis } from "./TokenDisplayBasis";
import type { ConversationDetailHeadProps } from "./type";
import { Button } from "./ui/Button";
import { t } from "../i18n/index";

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
  splitMode = false,
  masterCollapsed = false,
  onToggleMasterCollapsed,
  focusMode = false,
  onToggleFocusMode,
  sessionNav = null,
  onBack,
  onExport,
  onSummarize,
  onViewSummary,
}: ConversationDetailHeadProps) {
  const basis = useTokenDisplayBasis();
  const exporting = exportFormat !== null;
  const exportingMarkdown = exportFormat === "markdown" || exportFormat === "markdown_messages";
  const cannotExport = exporting || exportDisabled;
  const {
    open: markdownMenuOpen,
    setOpen: setMarkdownMenuOpen,
    rootRef: markdownMenuRef,
  } = useDismissible(false);
  const {
    open: infoOpen,
    setOpen: setInfoOpen,
    rootRef: infoRootRef,
  } = useDismissible(false);
  const sessionKey = `${session.source}:${session.session_id}`;
  const [seenSessionKey, setSeenSessionKey] = useState(sessionKey);
  if (seenSessionKey !== sessionKey) {
    setSeenSessionKey(sessionKey);
    if (infoOpen) {
      setInfoOpen(false);
    }
    if (markdownMenuOpen) {
      setMarkdownMenuOpen(false);
    }
  }

  const workNotesSummaries = conversationWorkNotesSummaries(session);
  const workNotesSnippet = conversationWorkNotesSnippet(session);
  const project = session.canonical_project?.trim() || session.project;
  const worktree = project !== session.project ? session.project : "";
  const tokens = displayedTokens(session, basis);
  const showBackButton = !splitMode || parentAvailable;
  const showSessionStepper = Boolean(sessionNav && (masterCollapsed || focusMode || !splitMode));
  const infoPanelId = `conversation-meta-sheet-${session.session_id.replaceAll(/[^a-zA-Z0-9_-]/g, "-")}`;

  function chooseMarkdownExport(format: "markdown" | "markdown_messages") {
    setMarkdownMenuOpen(false);
    onExport(format);
  }

  return (
    <section className="panel conversation-detail-head" ref={infoRootRef}>
      <div className="conversation-detail-bar">
        <div className="conversation-detail-identity">
          {splitMode && onToggleMasterCollapsed ? (
            <Button
              variant="icon"
              size="sm"
              className={
                masterCollapsed
                  ? "conversation-head-icon-btn is-active"
                  : "conversation-head-icon-btn"
              }
              aria-pressed={masterCollapsed}
              aria-label={masterCollapsed ? t("展开会话列表") : t("收起会话列表")}
              title={masterCollapsed ? t("展开会话列表 ([)") : t("收起会话列表 ([)")}
              onClick={onToggleMasterCollapsed}
            >
              <Icon name="panelLeft" size={14} />
            </Button>
          ) : null}
          {showBackButton ? (
            <Button onClick={onBack} size="sm" className="conversation-back-btn">
              <Icon name="chevron" size={13} />
              <span>{parentAvailable ? t("返回父会话") : t("返回目录")}</span>
            </Button>
          ) : null}
          {showSessionStepper && sessionNav ? (
            <div className="conversation-session-stepper" role="group" aria-label={t("本地会话目录")}>
              <Button
                variant="icon"
                size="sm"
                className="conversation-head-icon-btn"
                disabled={!sessionNav.canPrev}
                aria-label={t("上一场会话")}
                title={t("上一场会话 (K)")}
                onClick={sessionNav.onPrev}
              >
                <Icon name="chevron" size={12} className="conversation-turn-prev-icon" />
              </Button>
              <Button
                variant="icon"
                size="sm"
                className="conversation-head-icon-btn"
                disabled={!sessionNav.canNext}
                aria-label={t("下一场会话")}
                title={t("下一场会话 (J)")}
                onClick={sessionNav.onNext}
              >
                <Icon name="chevron" size={12} className="conversation-turn-next-icon" />
              </Button>
            </div>
          ) : null}
          <SourceIcon source={session.source} size={16} />
          <h2 className="conversation-detail-title" title={session.title || session.session_id}>
            {session.title || session.session_id}
          </h2>
          <Button
            variant="icon"
            size="sm"
            className={
              infoOpen
                ? "conversation-meta-toggle is-open"
                : "conversation-meta-toggle"
            }
            aria-expanded={infoOpen}
            aria-controls={infoPanelId}
            aria-label={infoOpen ? t("收起") : t("展开")}
            title={t("点击查看完整会话信息与恢复命令")}
            onClick={() => setInfoOpen((open) => !open)}
          >
            <Icon name="chevron" size={12} className="conversation-meta-caret" />
          </Button>
        </div>

        <div className="conversation-detail-tools">
          <div className="conversation-export-actions">
            {workNotesSummaries.length > 0 ? (
              <Button variant="text" onClick={onViewSummary}>
                {t("查看摘要")}
              </Button>
            ) : null}
            {session.generated_by_work_notes ? null : (
              <Button variant="text" onClick={onSummarize}>
                {t("生成摘要")}
              </Button>
            )}
            <SessionCarryControl
              source={session.source}
              sessionId={session.session_id}
              fileAvailable={fileAvailable}
            />
            <span className="conversation-export-cluster" aria-label={t("导出会话")}>
              <Icon name="download" size={13} />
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
              <span
                title={rawExportUnavailable ?? undefined}
                aria-label={rawExportUnavailable ?? undefined}
                tabIndex={rawExportUnavailable ? 0 : undefined}
              >
                <Button
                  variant="text"
                  onClick={() => onExport("json")}
                  disabled={cannotExport || Boolean(rawExportUnavailable)}
                >
                  {exportFormat === "json" ? <Spinner size={12} /> : null}
                  {t("原始文件")}
                </Button>
              </span>
            </span>
          </div>
          {onToggleFocusMode ? (
            <Button
              variant="icon"
              size="sm"
              className={
                focusMode
                  ? "conversation-head-icon-btn is-focus-active"
                  : "conversation-head-icon-btn"
              }
              aria-pressed={focusMode}
              aria-label={focusMode ? t("退出专注") : t("专注阅读")}
              title={focusMode ? t("退出专注 (Z / Esc)") : t("专注阅读 (Z)")}
              onClick={onToggleFocusMode}
            >
              <Icon name={focusMode ? "minimize" : "expand"} size={13} />
            </Button>
          ) : null}
        </div>
      </div>

      <div className="conversation-detail-subbar">
        <span className="conversation-detail-summary" title={conversationDetailSummary(session)}>
          {conversationDetailSummary(session)}
        </span>
        {tokens > 0 ? (
          <span className="conversation-detail-metric mono">{formatCompact(tokens)} tok</span>
        ) : null}
        {session.cost != null ? (
          <span className="conversation-detail-metric mono">
            {formatUsd(session.cost, session.unpriced)}
          </span>
        ) : null}
        {session.support_status === "experimental" ? (
          <span className="conversation-status status-experimental">
            {conversationStatusLabel(session.support_status)}
          </span>
        ) : null}
        {session.generated_by_work_notes ? (
          <span className="conversation-status status-generated">{workNotesGeneratedLabel()}</span>
        ) : null}
        {fileAvailable ? null : (
          <span className="conversation-file-unavailable">
            <Icon name="alertTriangle" size={11} />
            {conversationFileUnavailableLabel(session.source)}
          </span>
        )}
        {breadcrumb ? (
          <span className="conversation-breadcrumb" title={breadcrumb}>
            {breadcrumb}
          </span>
        ) : null}
        {workNotesSnippet ? (
          <button
            type="button"
            className="conversation-summary-pill"
            title={workNotesSnippet}
            onClick={onViewSummary}
          >
            <Icon name="notes" size={11} />
            <span>{workNotesSnippet}</span>
          </button>
        ) : null}
        {exportStatus ? (
          <span
            className={
              exportError ? "conversation-export-status is-error" : "conversation-export-status"
            }
            role={exportError ? "alert" : "status"}
            aria-live={exportError ? "assertive" : "polite"}
          >
            {exportStatus}
          </span>
        ) : null}
      </div>

      {infoOpen ? (
        <div
          id={infoPanelId}
          className="conversation-meta-sheet"
          role="region"
          aria-label={t("会话信息与恢复")}
        >
          <div className="conversation-meta-sheet-head">
            <div className="conversation-meta-sheet-title">
              <SourceLabel
                source={session.source}
                fallback={conversationSourceLabel(session.source)}
                size={14}
              />
              <span className={`conversation-status status-${session.support_status}`}>
                {conversationStatusLabel(session.support_status)}
              </span>
            </div>
            <p className="conversation-meta-sheet-fulltitle">{session.title || session.session_id}</p>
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
        </div>
      ) : null}
    </section>
  );
}
