import { t } from "../i18n/index";
import { Icon } from "../icons";
import { sourceLabel } from "../lib/format";
import type {
  SessionCarryPreviewDto,
  SessionCarryResultDto,
  SessionCarryTargetOptionDto,
} from "../types";
import { SessionResumeCommand } from "./SessionResumeCommand";
import { SourceIcon, SourceLabel } from "./SourceIcon";

export function SessionCarryTargetList({
  targets,
  selectedTarget,
  disabled,
  onSelect,
}: {
  targets: SessionCarryTargetOptionDto[];
  selectedTarget: string | null;
  disabled: boolean;
  onSelect: (target: string) => void;
}) {
  return (
    <div className="session-carry-targets" role="group" aria-label={t("选择目标工具")}>
      {targets.map((option) => {
        const selected = option.target === selectedTarget;
        const modeLabel = !option.available
          ? t("不可用")
          : option.mode === "opencode_cli"
            ? t("CLI 导入")
            : t("纯文件新建");
        return (
          <button
            key={option.target}
            type="button"
            className={
              selected ? "session-carry-target-btn is-selected" : "session-carry-target-btn"
            }
            aria-pressed={selected}
            disabled={!option.available || disabled}
            title={option.unavailable_reason ?? sourceLabel(option.target)}
            onClick={() => onSelect(option.target)}
          >
            <span className="session-carry-target-head">
              <span className="session-carry-target-name">
                <SourceIcon source={option.target} size={15} />
                <span>{sourceLabel(option.target)}</span>
              </span>
              <span className="session-carry-target-badge">{modeLabel}</span>
            </span>
            {!option.available && option.unavailable_reason ? (
              <span className="session-carry-target-reason">{option.unavailable_reason}</span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}

export function SessionCarryPreviewCard({ preview }: { preview: SessionCarryPreviewDto }) {
  return (
    <div className="session-carry-preview">
      <div className="session-carry-route">
        <SourceLabel source={preview.source} size={15} />
        <span className="session-carry-route-arrow" aria-hidden>
          →
        </span>
        <SourceLabel source={preview.target} size={15} />
      </div>

      <dl className="session-carry-stats" aria-label={t("流转预览")}>
        <div className="session-carry-stat">
          <dt>{t("消息")}</dt>
          <dd>{preview.stats.message_count}</dd>
        </div>
        <div className="session-carry-stat">
          <dt>{t("Shell 调用")}</dt>
          <dd>{preview.stats.shell_call_count}</dd>
        </div>
        <div className="session-carry-stat">
          <dt>{t("工具笔记")}</dt>
          <dd>{preview.stats.tool_note_count}</dd>
        </div>
        <div className="session-carry-stat">
          <dt>{t("图片")}</dt>
          <dd>{preview.stats.image_count}</dd>
        </div>
        <div className="session-carry-stat">
          <dt>{t("截断结果")}</dt>
          <dd>{preview.stats.truncated_tool_results}</dd>
        </div>
        <div className="session-carry-stat">
          <dt>{t("丢弃思考块")}</dt>
          <dd>{preview.stats.dropped_thinking_count}</dd>
        </div>
      </dl>

      <dl className="session-carry-meta">
        {preview.cwd ? (
          <div>
            <dt>{t("工作目录")}</dt>
            <dd className="mono">{preview.cwd}</dd>
          </div>
        ) : null}
        {preview.target_mode === "opencode_cli" ? (
          <div>
            <dt>{t("导入方式")}</dt>
            <dd>{t("通过官方 opencode session import 导入（不直写 SQLite）")}</dd>
          </div>
        ) : preview.target_root ? (
          <div>
            <dt>{t("写入目录")}</dt>
            <dd className="mono">{preview.target_root}</dd>
          </div>
        ) : null}
      </dl>

      <p className="session-carry-note">
        {t(
          "原会话全程只读零改动；历史助手消息标记 <synthetic> 且不携带计费 token，下轮摄取绝不双计也不触发未定价诊断。",
        )}
      </p>

      {preview.already_carried_session_id ? (
        <p className="session-carry-note is-cache">
          {t("源文件未变化，将直接复用已流转会话 {v0}，不重复创建文件。", {
            v0: preview.already_carried_session_id,
          })}
        </p>
      ) : null}

      {preview.warnings.length > 0 ? (
        <ul className="session-carry-warnings">
          {preview.warnings.map((warning) => (
            <li key={warning}>{warning}</li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

export function SessionCarryResultCard({ result }: { result: SessionCarryResultDto }) {
  return (
    <div className="session-carry-result">
      <div className="session-carry-result-head">
        <span className="session-carry-result-title">
          <Icon name="check" size={15} />
          {t("流转完成")}
        </span>
        {result.cached ? (
          <span className="session-carry-cached-pill">{t("已命中防重缓存")}</span>
        ) : null}
      </div>
      <div className="session-carry-route">
        <SourceLabel source={result.source} size={15} />
        <span className="session-carry-route-arrow" aria-hidden>
          →
        </span>
        <SourceLabel source={result.target} size={15} />
      </div>
      <p className="session-carry-note">
        {result.cached
          ? t("源文件未变化，已直接返回之前创建的同一目标会话，未产生重复文件。")
          : t("已创建新会话，可立即复制恢复命令或在首选终端打开继续工作。")}
      </p>
      <dl className="session-carry-meta">
        <div>
          <dt>{t("目标会话 ID")}</dt>
          <dd className="mono">{result.target_session_id}</dd>
        </div>
        {result.target_path ? (
          <div>
            <dt>{t("目标文件")}</dt>
            <dd className="mono">{result.target_path}</dd>
          </div>
        ) : null}
        {result.cwd ? (
          <div>
            <dt>{t("工作目录")}</dt>
            <dd className="mono">{result.cwd}</dd>
          </div>
        ) : null}
      </dl>
      <SessionResumeCommand
        source={result.target}
        sessionId={result.target_session_id}
        cwd={result.cwd}
        resume={result.resume}
      />
    </div>
  );
}
