//! 跨平台会话终端偏好、可用性探测、安全命令转义、Codex 供应商自愈与可注入执行器。

pub mod codex_provider;
pub mod command;
pub mod detect;
pub mod executor;
pub mod prefs;

use std::path::Path;

use crate::domain::{
    CodexProviderResolutionStatus, ConversationSessionRow, OpenTerminalResultDto, SessionResumeDto,
    Source, TerminalPlatform,
};
use crate::scan_paths::ScanEnv;

pub use codex_provider::{
    read_codex_config_summary, read_rollout_model_provider, resolve_codex_provider,
    resolve_codex_provider_for_session, CodexConfigSummary,
};
pub use command::{
    build_launch_spec, build_resume_plan, detect_wsl_target, encode_powershell_command,
    quote_posix, quote_powershell, ResumePlan, TerminalLaunchSpec, WslTarget,
};
pub use detect::{
    detect_terminals, prefs_view, resolve_terminal, SystemTerminalProbe, TerminalProbe,
    TerminalSpec,
};
pub use executor::{SystemTerminalExecutor, TerminalExecutor};
pub use prefs::{load_prefs, prefs_path, save_prefs, PREFS_NAME};

#[derive(Debug, Clone, Copy)]
pub struct SessionResumeTarget<'a> {
    pub source: Source,
    pub session_id: &'a str,
    pub cwd: Option<&'a str>,
    pub source_files: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSessionResume {
    pub dto: SessionResumeDto,
    pub plan: Option<ResumePlan>,
}

pub fn resolve_session_resume(
    home: &Path,
    source: Source,
    session: &ConversationSessionRow,
) -> SessionResumeDto {
    let env = ScanEnv::capture_for_home(home);
    let files = session_source_files(session);
    resolve_session_resume_with_env(
        &env,
        SessionResumeTarget {
            source,
            session_id: &session.session_id,
            cwd: Some(session.project.as_str()),
            source_files: &files,
        },
        TerminalPlatform::current(),
    )
    .dto
}

pub fn resolve_session_resume_with_env(
    env: &ScanEnv,
    target: SessionResumeTarget<'_>,
    platform: TerminalPlatform,
) -> ResolvedSessionResume {
    // Antigravity 的项目字段只存目录名，CLI 会按会话 ID 选回原项目。
    let cwd = target.cwd.filter(|_| target.source != Source::Agy);
    let wsl = detect_wsl_target(platform, cwd, target.source_files);
    let codex_provider = if target.source == Source::Codex {
        resolve_codex_provider_for_session(env, target.source_files, wsl.is_some())
    } else {
        None
    };
    let provider_override = codex_provider
        .as_ref()
        .filter(|item| item.status == CodexProviderResolutionStatus::Overridden)
        .map(|item| item.rollout_provider.as_str());

    match build_resume_plan(
        target.source,
        target.session_id,
        cwd,
        target.source_files,
        provider_override,
        platform,
    ) {
        Ok(plan) => {
            let dto = SessionResumeDto {
                command: Some(plan.display_command.clone()),
                unavailable_reason: None,
                codex_provider,
                wsl_distro: plan.wsl.as_ref().map(|item| item.distro.clone()),
            };
            ResolvedSessionResume {
                dto,
                plan: Some(plan),
            }
        }
        Err(reason) => ResolvedSessionResume {
            dto: SessionResumeDto {
                command: None,
                unavailable_reason: Some(reason),
                codex_provider: None,
                wsl_distro: None,
            },
            plan: None,
        },
    }
}

pub fn open_session_in_terminal_with(
    prefs_path: &Path,
    env: &ScanEnv,
    target: SessionResumeTarget<'_>,
    platform: TerminalPlatform,
    probe: &dyn TerminalProbe,
    executor: &dyn TerminalExecutor,
) -> Result<OpenTerminalResultDto, String> {
    let resolved = resolve_session_resume_with_env(env, target, platform);
    let plan = resolved.plan.ok_or_else(|| {
        resolved
            .dto
            .unavailable_reason
            .unwrap_or_else(|| "无法生成该会话的恢复命令".to_string())
    })?;
    let prefs = load_prefs(prefs_path);
    let terminal = resolve_terminal(&prefs, platform, probe)?;
    let spec = build_launch_spec(&plan, platform, &terminal, probe)?;
    executor.spawn(&spec)?;
    Ok(OpenTerminalResultDto {
        terminal_id: terminal.id,
        terminal_name: terminal.label,
        command: plan.display_command,
        manual_paste_required: spec.manual_paste_required,
        codex_provider: resolved.dto.codex_provider,
    })
}

pub(crate) fn session_source_files(session: &ConversationSessionRow) -> Vec<String> {
    if !session.source_files.is_empty() {
        return session.source_files.clone();
    }
    if session.source_file.trim().is_empty() {
        Vec::new()
    } else {
        vec![session.source_file.clone()]
    }
}
