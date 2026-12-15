use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::domain::{
    work_notes_language, WorkNotesDto, WorkNotesJobStatus, WorkNotesProgressDto, WorkNotesRange,
};

/// 共享本机 CLI 生成互斥闸门的任务身份：工作纪要与报告 Stage 3 叙事增强互斥（ADR 0039）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliTaskKind {
    WorkNotes,
    ReportNarrative,
}

/// 进程内唯一本机 CLI 总结互斥闸门：工作纪要与报告叙事增强共享，避免并发 spawn 冲突。
#[derive(Default)]
pub struct CliGenerationGate {
    active: Mutex<Option<CliTaskKind>>,
}

/// RAII 租约：持锁任务结束、取消、失败或异常 unwind 时自动释放闸门。
pub struct CliGateLease {
    gate: Arc<CliGenerationGate>,
    kind: CliTaskKind,
}

impl Drop for CliGateLease {
    fn drop(&mut self) {
        if let Ok(mut active) = self.gate.active.lock() {
            if *active == Some(self.kind) {
                *active = None;
            }
        }
    }
}

impl CliGenerationGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_acquire(self: &Arc<Self>, kind: CliTaskKind) -> Result<CliGateLease, String> {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(current) = *active {
            return Err(match (current, kind) {
                (CliTaskKind::WorkNotes, CliTaskKind::WorkNotes) => "正在生成工作纪要".to_string(),
                (CliTaskKind::WorkNotes, CliTaskKind::ReportNarrative) => {
                    "工作纪要正在使用本机 CLI 生成，请等待完成或先取消工作纪要任务".to_string()
                }
                (CliTaskKind::ReportNarrative, CliTaskKind::WorkNotes) => {
                    "报告叙事增强正在使用本机 CLI 生成，请等待完成或先取消报告叙事任务".to_string()
                }
                (CliTaskKind::ReportNarrative, CliTaskKind::ReportNarrative) => {
                    "正在生成报告叙事增强".to_string()
                }
            });
        }
        *active = Some(kind);
        Ok(CliGateLease {
            gate: Arc::clone(self),
            kind,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionKey {
    pub source: String,
    pub session_id: String,
    pub engine: String,
    pub model: String,
    pub language: String,
}

struct JobState {
    status: WorkNotesJobStatus,
    range: Option<WorkNotesRange>,
    engine_id: Option<String>,
    model: Option<String>,
    language: Option<String>,
    done: u32,
    total: u32,
    current_title: String,
    error: String,
    result: Option<WorkNotesDto>,
    completed: HashMap<SessionKey, String>,
    lease: Option<CliGateLease>,
}

impl Default for JobState {
    fn default() -> Self {
        Self {
            status: WorkNotesJobStatus::Idle,
            range: None,
            engine_id: None,
            model: None,
            language: None,
            done: 0,
            total: 0,
            current_title: String::new(),
            error: String::new(),
            result: None,
            completed: HashMap::new(),
            lease: None,
        }
    }
}

/// 后台任务把进度写进这里，前端轮询。取消用独立原子标志，好让 spawn 的 CLI 立刻停。
pub struct WorkNotesJob {
    cancel: AtomicBool,
    gate: Arc<CliGenerationGate>,
    state: Mutex<JobState>,
}

impl Default for WorkNotesJob {
    fn default() -> Self {
        Self::with_gate(Arc::new(CliGenerationGate::new()))
    }
}

impl WorkNotesJob {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_gate(gate: Arc<CliGenerationGate>) -> Self {
        Self {
            cancel: AtomicBool::new(false),
            gate,
            state: Mutex::new(JobState::default()),
        }
    }

    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.cancel
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn clear_completed_if_idle(&self) -> Result<(), String> {
        let mut state = self.lock()?;
        if state.status != WorkNotesJobStatus::Running {
            state.completed.clear();
        }
        Ok(())
    }

    pub fn begin(
        &self,
        range: &WorkNotesRange,
        engine_id: &str,
        model: Option<&str>,
        language: &str,
    ) -> Result<(), String> {
        let mut state = self.lock()?;
        if state.status == WorkNotesJobStatus::Running {
            return Err("正在生成工作纪要".to_string());
        }
        let lease = self.gate.try_acquire(CliTaskKind::WorkNotes)?;
        let model = model
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string);
        let language = work_notes_language(language).to_string();
        let reuse = matches!(
            state.status,
            WorkNotesJobStatus::Cancelled | WorkNotesJobStatus::Error
        ) && state.range.as_ref() == Some(range)
            && state.engine_id.as_deref() == Some(engine_id)
            && state.model == model
            && state.language.as_deref() == Some(language.as_str());
        if !reuse {
            state.completed.clear();
        }
        state.range = Some(range.clone());
        state.engine_id = Some(engine_id.to_string());
        state.model = model;
        state.language = Some(language);
        state.status = WorkNotesJobStatus::Running;
        state.error.clear();
        state.result = None;
        state.done = state.completed.len() as u32;
        state.total = 0;
        state.current_title.clear();
        state.lease = Some(lease);
        self.cancel.store(false, Ordering::SeqCst);
        Ok(())
    }

    pub fn begin_session_summary(
        &self,
        engine_id: &str,
        model: Option<&str>,
    ) -> Result<(), String> {
        let mut state = self.lock()?;
        if state.status == WorkNotesJobStatus::Running {
            return Err("正在生成工作纪要".to_string());
        }
        let lease = self.gate.try_acquire(CliTaskKind::WorkNotes)?;
        let model = model
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string);
        state.completed.clear();
        state.range = None;
        state.engine_id = Some(engine_id.to_string());
        state.model = model;
        state.status = WorkNotesJobStatus::Running;
        state.error.clear();
        state.result = None;
        state.done = 0;
        state.total = 1;
        state.current_title.clear();
        state.lease = Some(lease);
        self.cancel.store(false, Ordering::SeqCst);
        Ok(())
    }

    pub(crate) fn run_generation(
        &self,
        run: impl FnOnce() -> Result<WorkNotesDto, String>,
    ) -> Result<(), String> {
        self.finish(catch_worker_panic(run))
    }

    pub(crate) fn run_session_summary<T>(
        &self,
        run: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let result = catch_worker_panic(run);
        self.finish_session_summary(result.as_ref().map(|_| ()).map_err(Clone::clone))?;
        result
    }

    pub fn finish_session_summary(&self, result: Result<(), String>) -> Result<(), String> {
        let cancelled = self.is_cancelled()
            || result
                .as_ref()
                .err()
                .is_some_and(|error| error == CANCELLED_MESSAGE);
        let mut state = self.lock()?;
        state.lease = None;
        if cancelled {
            state.status = WorkNotesJobStatus::Cancelled;
            state.current_title.clear();
            state.error.clear();
            state.result = None;
            return Ok(());
        }
        match result {
            Ok(()) => {
                state.status = WorkNotesJobStatus::Done;
                state.current_title.clear();
                state.error.clear();
                state.result = None;
                state.completed.clear();
            }
            Err(error) => {
                state.status = WorkNotesJobStatus::Error;
                state.current_title.clear();
                state.error = error;
                state.result = None;
            }
        }
        Ok(())
    }

    pub fn set_total(&self, total: u32) -> Result<(), String> {
        let mut state = self.lock()?;
        state.total = total;
        Ok(())
    }

    pub fn set_current(&self, title: &str) -> Result<(), String> {
        let mut state = self.lock()?;
        state.current_title = title.to_string();
        Ok(())
    }

    pub fn completed_summary(&self, key: &SessionKey) -> Result<Option<String>, String> {
        let state = self.lock()?;
        Ok(state.completed.get(key).cloned())
    }

    pub fn record_completed(&self, key: SessionKey, summary: String) -> Result<(), String> {
        let mut state = self.lock()?;
        state.completed.insert(key, summary);
        state.done = state.done.saturating_add(1);
        Ok(())
    }

    pub fn record_processed(&self) -> Result<(), String> {
        let mut state = self.lock()?;
        state.done = state.done.saturating_add(1);
        Ok(())
    }

    pub fn finish(&self, result: Result<WorkNotesDto, String>) -> Result<(), String> {
        let cancelled = self.is_cancelled()
            || result
                .as_ref()
                .err()
                .is_some_and(|error| error == CANCELLED_MESSAGE);
        let mut state = self.lock()?;
        state.lease = None;
        if cancelled {
            state.status = WorkNotesJobStatus::Cancelled;
            state.current_title.clear();
            state.error.clear();
            state.result = None;
            return Ok(());
        }
        match result {
            Ok(dto) => {
                state.status = WorkNotesJobStatus::Done;
                state.current_title.clear();
                state.error.clear();
                state.result = Some(dto);
                state.completed.clear();
            }
            Err(error) => {
                state.status = WorkNotesJobStatus::Error;
                state.current_title.clear();
                state.error = error;
                state.result = None;
            }
        }
        Ok(())
    }

    pub fn snapshot(&self) -> Result<WorkNotesProgressDto, String> {
        let state = self.lock()?;
        Ok(WorkNotesProgressDto {
            status: state.status,
            done: state.done,
            total: state.total,
            current_title: state.current_title.clone(),
            error: state.error.clone(),
            result: state.result.clone(),
        })
    }

    #[cfg(test)]
    pub fn completed_session_ids(&self) -> Vec<String> {
        let state = self.state.lock().expect("work notes job");
        let mut ids: Vec<String> = state
            .completed
            .keys()
            .map(|key| key.session_id.clone())
            .collect();
        ids.sort();
        ids
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, JobState>, String> {
        self.state
            .lock()
            .map_err(|error| format!("工作纪要任务锁损坏：{error}"))
    }
}

pub const CANCELLED_MESSAGE: &str = "已取消";

fn catch_worker_panic<T>(run: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err("工作纪要后台任务异常终止，请重试".to_string()))
}
